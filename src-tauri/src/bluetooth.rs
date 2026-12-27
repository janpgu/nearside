use nearside::{
    descriptor,
    reports::{Report, Subscriptions},
};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU64, Ordering::SeqCst},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothAdapter, BluetoothError, BluetoothLEDevice, BluetoothUuidHelper,
            GenericAttributeProfile::{
                GattCharacteristicProperties as Props,
                GattServiceProviderAdvertisementStatus as Advertising, *,
            },
        },
        Radios::RadioState,
    },
    Foundation::TypedEventHandler,
    Storage::Streams::{DataReader, DataWriter, IBuffer},
    Win32::Foundation::ERROR_TIMEOUT,
    core::{Error, HSTRING, Result, RuntimeType},
};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

const SETUP_TIMEOUT: Duration = Duration::from_secs(3);
const SEND_TIMEOUT: Duration = Duration::from_millis(200);
pub const TIMEOUT_MESSAGE: &str = "Bluetooth timed out. Restart Bluetooth sharing.";

// Keep WinRT objects on their original thread. A late completion can only
// signal its own abandoned channel, never a later operation or session.
fn wait<T: RuntimeType>(operation: IAsyncOperation<T>, timeout: Duration) -> Result<T> {
    let (send, receive) = mpsc::sync_channel(1);
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = send.try_send(());
        Ok(())
    }))?;
    match receive.recv_timeout(timeout) {
        Ok(()) => operation.GetResults(),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(fail("Bluetooth operation ended unexpectedly."))
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // Cancellation is advisory. Never assume a timed-out press was lost.
            let _ = operation.Cancel();
            Err(Error::from_hresult(ERROR_TIMEOUT.to_hresult()))
        }
    }
}

// A timed-out press may already be on the phone. Permit only neutral
// reports during cleanup, with one shared deadline across all retries.
fn send_budget(deadline: Option<Instant>, release: bool, now: Instant) -> Result<Duration> {
    match deadline {
        None => Ok(SEND_TIMEOUT),
        Some(end) if release && end > now => Ok(end - now),
        Some(_) => Err(Error::from_hresult(ERROR_TIMEOUT.to_hresult())),
    }
}

pub fn message(error: Error) -> String {
    if error.code() == ERROR_TIMEOUT.to_hresult() {
        TIMEOUT_MESSAGE.into()
    } else {
        error.to_string()
    }
}

fn fail(message: impl AsRef<str>) -> Error {
    Error::new(windows::Win32::Foundation::E_FAIL, message.as_ref())
}

fn buffer(data: &[u8]) -> Result<IBuffer> {
    let writer = DataWriter::new()?;
    writer.WriteBytes(data)?;
    writer.DetachBuffer()
}

fn check(status: BluetoothError, operation: &str) -> Result<()> {
    let reason = match status {
        BluetoothError::Success => return Ok(()),
        BluetoothError::RadioNotAvailable | BluetoothError::DisabledByUser => "turn on Bluetooth",
        BluetoothError::ResourceInUse => "close other Bluetooth sharing apps",
        BluetoothError::DisabledByPolicy => "blocked by Windows policy",
        BluetoothError::NotSupported | BluetoothError::TransportNotSupported => {
            "check adapter and driver support"
        }
        _ => "check Bluetooth and retry",
    };
    Err(fail(format!(
        "{operation} failed ({}), {reason}.",
        status.0
    )))
}

fn service(id: u32) -> Result<GattServiceProvider> {
    let result = wait(
        GattServiceProvider::CreateAsync(BluetoothUuidHelper::FromShortId(id)?)?,
        SETUP_TIMEOUT,
    )?;
    check(result.Error()?, "Bluetooth service registration")?;
    result.ServiceProvider()
}

fn add(
    service: &GattServiceProvider,
    id: u32,
    props: Props,
    data: Option<&[u8]>,
) -> Result<GattLocalCharacteristic> {
    let params = GattLocalCharacteristicParameters::new()?;
    params.SetCharacteristicProperties(props)?;
    params.SetReadProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
    params.SetWriteProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
    if let Some(data) = data {
        params.SetStaticValue(&buffer(data)?)?;
    }
    let result = wait(
        service
            .Service()?
            .CreateCharacteristicAsync(BluetoothUuidHelper::FromShortId(id)?, &params)?,
        SETUP_TIMEOUT,
    )?;
    check(result.Error()?, "Characteristic registration")?;
    result.Characteristic()
}

struct Link {
    revision: AtomicU64,
    protocol: AtomicU8,
    suspended: AtomicBool,
    failed: AtomicBool,
    advertising_error: AtomicI32,
}

impl Link {
    fn invalidate(&self) {
        self.revision.fetch_add(1, SeqCst);
    }
    fn usable(&self) -> bool {
        !self.failed.load(SeqCst) && !self.suspended.load(SeqCst) && self.protocol.load(SeqCst) == 1
    }
    fn finish(&self, result: Result<()>) -> Result<()> {
        if result.is_err() {
            self.failed.store(true, SeqCst);
            self.invalidate();
        }
        result
    }
}

// Read requests always return an idle report. A second client must never read a key or touch.
fn serve_reads(
    characteristic: &GattLocalCharacteristic,
    link: Arc<Link>,
    report: Option<Report>,
) -> Result<()> {
    characteristic.ReadRequested(&TypedEventHandler::<
        GattLocalCharacteristic,
        GattReadRequestedEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let deferral = args.GetDeferral()?;
        let result = (|| {
            let request = wait(args.GetRequestAsync()?, SETUP_TIMEOUT)?;
            let protocol = [link.protocol.load(SeqCst)];
            let data = report.map(Report::idle).unwrap_or(&protocol);
            request.RespondWithValue(&buffer(data)?)
        })();
        link.finish(result.and(deferral.Complete()))
    }))?;
    Ok(())
}

fn serve_writes(
    characteristic: &GattLocalCharacteristic,
    link: Arc<Link>,
    protocol: bool,
) -> Result<()> {
    characteristic.WriteRequested(&TypedEventHandler::<
        GattLocalCharacteristic,
        GattWriteRequestedEventArgs,
    >::new(move |_, args| {
        let args = args.ok()?;
        let deferral = args.GetDeferral()?;
        let result = (|| {
            let request = wait(args.GetRequestAsync()?, SETUP_TIMEOUT)?;
            let data = request.Value()?;
            if data.Length()? == 1 {
                let value = DataReader::FromBuffer(&data)?.ReadByte()?;
                if value <= 1 {
                    if protocol {
                        link.protocol.store(value, SeqCst)
                    } else {
                        link.suspended.store(value == 0, SeqCst)
                    }
                    link.invalidate();
                }
            }
            if request.Option()? == GattWriteOption::WriteWithResponse {
                request.Respond()?;
            }
            Ok(())
        })();
        link.finish(result.and(deferral.Complete()))
    }))?;
    Ok(())
}

fn advertising(status: Advertising) -> bool {
    matches!(
        status,
        Advertising::Started | Advertising::StartedWithoutAllAdvertisementData
    )
}

fn battery(params: &GattServiceProviderAdvertisingParameters) -> Result<GattServiceProvider> {
    let battery = service(0x180f)?;
    add(&battery, 0x2a19, Props::Read, Some(&[100]))?;
    battery.StartAdvertisingWithParameters(params)?;
    Ok(battery)
}

struct Phone {
    id: HSTRING,
    device: BluetoothLEDevice,
    revision: u64,
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = self.device.Close();
    }
}

pub struct Peripheral {
    hid: GattServiceProvider,
    battery: Result<GattServiceProvider>,
    reports: Vec<GattLocalCharacteristic>,
    link: Arc<Link>,
    started: Instant,
    active: bool,
    phone: Option<Phone>,
    release_deadline: Cell<Option<Instant>>,
}

#[derive(Default)]
pub struct Discovery {
    pub device: Option<String>,
    pub ambiguous: bool,
    pub message: String,
    pub revision: Option<u64>,
    pub available: Subscriptions,
}

pub fn check_adapter() -> Result<()> {
    let adapter = wait(BluetoothAdapter::GetDefaultAsync()?, SETUP_TIMEOUT)?;
    if !adapter.IsLowEnergySupported()? || !adapter.IsPeripheralRoleSupported()? {
        return Err(fail("This adapter lacks Bluetooth LE peripheral support."));
    }
    if wait(adapter.GetRadioAsync()?, SETUP_TIMEOUT)?.State()? != RadioState::On {
        return Err(fail("Turn on Bluetooth in Windows and retry."));
    }
    Ok(())
}

impl Peripheral {
    pub fn start() -> Result<Self> {
        check_adapter()?;
        let link = Arc::new(Link {
            revision: AtomicU64::new(1),
            protocol: AtomicU8::new(1),
            suspended: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            advertising_error: AtomicI32::new(0),
        });
        let hid = service(0x1812)?;
        add(&hid, 0x2a4a, Props::Read, Some(&[0x11, 1, 0, 2]))?;
        add(&hid, 0x2a4b, Props::Read, Some(&descriptor::descriptor()))?;
        let control = add(&hid, 0x2a4c, Props::WriteWithoutResponse, None)?;
        serve_writes(&control, link.clone(), false)?;
        let mode = add(
            &hid,
            0x2a4e,
            Props::Read | Props::WriteWithoutResponse,
            None,
        )?;
        serve_reads(&mode, link.clone(), None)?;
        serve_writes(&mode, link.clone(), true)?;
        let mut reports = Vec::new();
        for id in Report::ALL {
            let report = add(&hid, 0x2a4d, Props::Read | Props::Notify, None)?;
            serve_reads(&report, link.clone(), Some(id))?;
            let state = link.clone();
            report.SubscribedClientsChanged(&TypedEventHandler::new(move |_, _| {
                state.invalidate();
                Ok(())
            }))?;
            let reference = GattLocalDescriptorParameters::new()?;
            reference.SetReadProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
            reference.SetStaticValue(&buffer(&[id as u8, 1])?)?;
            let result = wait(
                report
                    .CreateDescriptorAsync(BluetoothUuidHelper::FromShortId(0x2908)?, &reference)?,
                SETUP_TIMEOUT,
            )?;
            check(result.Error()?, "Report reference")?;
            reports.push(report);
        }
        let state = link.clone();
        hid.AdvertisementStatusChanged(&TypedEventHandler::<
            GattServiceProvider,
            GattServiceProviderAdvertisementStatusChangedEventArgs,
        >::new(move |_, args| {
            let args = args.ok()?;
            if !advertising(args.Status()?) {
                state.advertising_error.store(args.Error()?.0, SeqCst);
                state.invalidate();
            }
            Ok(())
        }))?;
        let params = GattServiceProviderAdvertisingParameters::new()?;
        params.SetIsConnectable(true)?;
        params.SetIsDiscoverable(true)?;
        hid.StartAdvertisingWithParameters(&params)?;
        Ok(Self {
            hid,
            battery: battery(&params),
            reports,
            link,
            started: Instant::now(),
            active: false,
            phone: None,
            release_deadline: Cell::new(None),
        })
    }

    fn revision(&self) -> u64 {
        self.link.revision.load(SeqCst)
    }

    // Examine every report even when sending only one. Reject a second client on any collection.
    fn clients(&self) -> Result<Vec<(usize, HSTRING, GattSubscribedClient)>> {
        let mut clients = Vec::new();
        for (index, report) in self.reports.iter().enumerate() {
            let list = report.SubscribedClients()?;
            for i in 0..list.Size()? {
                let client = list.GetAt(i)?;
                clients.push((index, client.Session()?.DeviceId()?.Id()?, client));
            }
        }
        Ok(clients)
    }

    pub fn refresh(&mut self) -> Result<Discovery> {
        let mut info = Discovery::default();
        if self.link.failed.load(SeqCst) {
            return Err(fail("Bluetooth request failed. Restart Bluetooth sharing."));
        }
        let status = self.hid.AdvertisementStatus()?;
        if !advertising(status) {
            if self.active || self.started.elapsed() >= Duration::from_secs(3) {
                check(
                    BluetoothError(self.link.advertising_error.load(SeqCst)),
                    "HID advertising",
                )?;
                return Err(fail(format!(
                    "HID advertising stopped ({}). Check Bluetooth and retry.",
                    status.0
                )));
            }
            info.message = "Starting Bluetooth advertising…".into();
            return Ok(info);
        }
        self.active = true;
        let revision = self.revision();
        let clients = self.clients()?;
        let Some((_, id, _)) = clients.first() else {
            self.phone = None;
            self.link.suspended.store(false, SeqCst);
            self.link.protocol.store(1, SeqCst);
            let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "this PC".into());
            info.message = format!("Select {name} in iPhone Bluetooth settings");
            return Ok(info);
        };
        if id.is_empty()
            || !nearside::safety::single_target(id, clients.iter().map(|(_, other, _)| other))
        {
            self.phone = None;
            info.ambiguous = true;
            info.message = "Keep only the mirrored phone connected.".into();
            return Ok(info);
        }
        info.message = "Waiting for a paired HID subscriber…".into();
        // A different subscriber invalidates the displayed target even if Windows
        // has not delivered SubscribedClientsChanged yet and its name is identical.
        if self.phone.as_ref().is_some_and(|p| p.id != *id) {
            self.link.invalidate();
            self.phone = None;
            return Ok(info);
        }
        if self.phone.as_ref().is_none_or(|p| p.revision != revision) {
            self.phone = None;
            let device = wait(BluetoothLEDevice::FromIdAsync(id)?, SETUP_TIMEOUT)?;
            self.phone = Some(Phone {
                id: id.clone(),
                device,
                revision,
            });
        }
        let phone = self.phone.as_ref().unwrap();
        if !phone.device.DeviceInformation()?.Pairing()?.IsPaired()? {
            self.phone = None;
            return Ok(info);
        }
        let name = phone.device.Name()?.to_string();
        if name.trim().is_empty() || !self.link.usable() {
            info.message = "Check the phone name, HID protocol and sleep state.".into();
            return Ok(info);
        }
        for (index, _, client) in clients {
            if client.Session()?.SessionStatus()? == GattSessionStatus::Active {
                info.available[index] = true;
            }
        }
        if self.revision() == revision {
            info.revision = Some(revision);
            info.device = Some(phone.id.to_string());
            info.message = format!("Paired with {name}");
        }
        Ok(info)
    }

    pub fn timed_out(&self) -> bool {
        self.release_deadline.get().is_some()
    }

    pub fn notify(
        &self,
        revision: u64,
        report: Report,
        data: &[u8],
        release: bool,
        permitted: impl FnOnce() -> bool,
    ) -> Result<bool> {
        let changed = || fail("Bluetooth subscription changed. Check the pairing.");
        let phone = self.phone.as_ref().ok_or_else(changed)?;
        if !advertising(self.hid.AdvertisementStatus()?)
            || !self.link.usable()
            || !phone.device.DeviceInformation()?.Pairing()?.IsPaired()?
            || revision != phone.revision
        {
            return Err(changed());
        }
        let index = report as usize - 1;
        let mut target = None;
        for (i, id, client) in self.clients()? {
            if id != phone.id {
                return Err(changed());
            }
            if i == index && client.Session()?.SessionStatus()? == GattSessionStatus::Active {
                target = Some(client);
            }
        }
        let target = target.ok_or_else(changed)?;
        let value = buffer(data)?;
        if self.revision() != revision {
            return Err(changed());
        }
        if !permitted() {
            return Ok(false);
        }
        let timeout = send_budget(self.release_deadline.get(), release, Instant::now())?;
        let result = wait(
            self.reports[index].NotifyValueForSubscribedClientAsync(&value, &target)?,
            timeout,
        )
        .inspect_err(|error| {
            if error.code() == ERROR_TIMEOUT.to_hresult() && !self.timed_out() {
                self.release_deadline
                    .set(Some(Instant::now() + SEND_TIMEOUT));
            }
        })?;
        if result.Status()? != GattCommunicationStatus::Success {
            return Err(fail("Bluetooth send failed. Reconnect the phone."));
        }
        Ok(true)
    }
}

impl Drop for Peripheral {
    fn drop(&mut self) {
        let _ = self.hid.StopAdvertising();
        if let Ok(battery) = &self.battery {
            let _ = battery.StopAdvertising();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_blocks_presses_and_caps_all_remaining_releases() {
        let now = Instant::now();
        let deadline = Some(now + SEND_TIMEOUT);
        assert!(send_budget(deadline, false, now).is_err());
        assert_eq!(
            send_budget(deadline, true, now + SEND_TIMEOUT / 2).unwrap(),
            SEND_TIMEOUT / 2
        );
        assert!(send_budget(deadline, true, now + SEND_TIMEOUT).is_err());
    }

    #[test]
    fn winrt_wait_preserves_results_and_errors() {
        assert_eq!(
            wait(IAsyncOperation::ready(Ok(42u32)), SEND_TIMEOUT).unwrap(),
            42
        );
        let error = Error::from_hresult(windows::Win32::Foundation::E_ACCESSDENIED);
        assert_eq!(
            wait(
                IAsyncOperation::<u32>::ready(Err(error.clone())),
                SEND_TIMEOUT
            )
            .unwrap_err()
            .code(),
            error.code()
        );
    }

    #[test]
    fn stalled_operation_cannot_complete_the_next_wait() {
        let (resume, stalled) = mpsc::channel();
        let slow = IAsyncOperation::spawn(move || {
            let _ = stalled.recv_timeout(Duration::from_secs(5));
            Ok(1u32)
        });
        let result = wait(slow, Duration::from_millis(20));
        let error = result.unwrap_err();
        assert_eq!(error.code(), ERROR_TIMEOUT.to_hresult());
        assert_eq!(message(error), TIMEOUT_MESSAGE);
        resume.send(()).unwrap();
        assert_eq!(
            wait(IAsyncOperation::spawn(|| Ok(2u32)), SETUP_TIMEOUT).unwrap(),
            2
        );
    }
}
