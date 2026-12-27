using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using Nearside.Core;
using Windows.Devices.Bluetooth;
using Windows.Devices.Bluetooth.GenericAttributeProfile;
using Windows.Devices.Radios;
using static Windows.Devices.Bluetooth.GenericAttributeProfile.GattCharacteristicProperties;
using static Windows.Devices.Bluetooth.GenericAttributeProfile.GattProtectionLevel;

namespace Nearside;

internal sealed class HidPeripheral : IDisposable
{
    private readonly Dictionary<ReportId, GattLocalCharacteristic> reports = [];
    private readonly AdvertisingStartup startup = new();
    private readonly Stopwatch advertisingTime = new();
    private volatile BluetoothError advertisingError;
    private GattServiceProvider? provider;
    private GattServiceProvider? battery;
    private string? batteryError;
    private BluetoothLEDevice? phone;
    private int revision;
    private volatile byte protocolMode = 1;
    private volatile bool suspended;
    private volatile bool requestFailed;

    public InputTarget? Verified { get; private set; }
    public int Revision => Volatile.Read(ref revision);

    public async Task StartAsync()
    {
        var adapter = await BluetoothAdapter.GetDefaultAsync()
            ?? throw new InvalidOperationException("No Bluetooth adapter found.");
        if (!adapter.IsLowEnergySupported || !adapter.IsPeripheralRoleSupported)
            throw new InvalidOperationException("The Bluetooth adapter lacks LE peripheral support.");
        if ((await adapter.GetRadioAsync())?.State == RadioState.Off)
            throw new InvalidOperationException("Turn on Bluetooth in Windows and retry.");

        var result = await GattServiceProvider.CreateAsync(Uuid(0x1812));
        Check(result.Error, "publish Bluetooth HID");
        provider = result.ServiceProvider;

        await AddAsync(0x2A4A, Read, [0x11, 0x01, 0, 0x02]);
        await AddAsync(0x2A4B, Read, ReportMap.Descriptor.ToArray());
        var control = await AddAsync(0x2A4C, WriteWithoutResponse);
        control.WriteRequested += (_, args) => HandleWrite(args, false);
        var mode = await AddAsync(0x2A4E, Read | WriteWithoutResponse);
        mode.ReadRequested += (_, args) => HandleRead(args, [protocolMode]);
        mode.WriteRequested += (_, args) => HandleWrite(args, true);

        foreach (var id in Enum.GetValues<ReportId>())
        {
            var report = await AddAsync(0x2A4D, Read | Notify);
            // A GATT read must never expose another subscriber's keystrokes or touches.
            report.ReadRequested += (_, args) => HandleRead(args, HidAction.Idle(id));
            report.SubscribedClientsChanged += (_, _) => Interlocked.Increment(ref revision);
            var reference = await report.CreateDescriptorAsync(Uuid(0x2908), new GattLocalDescriptorParameters
            {
                StaticValue = new byte[] { (byte)id, 1 }.AsBuffer(),
                ReadProtectionLevel = EncryptionRequired
            });
            Check(reference.Error, $"register {id} reference");
            reports.Add(id, report);
        }

        var parameters = new GattServiceProviderAdvertisingParameters
        {
            IsConnectable = true,
            IsDiscoverable = true
        };
        provider.AdvertisementStatusChanged += OnAdvertisementStatusChanged;
        provider.StartAdvertising(parameters);
        advertisingTime.Start();
        await StartBatteryAsync(parameters);
    }

    private async Task StartBatteryAsync(GattServiceProviderAdvertisingParameters parameters)
    {
        // HOGP includes a primary Battery Service. The virtual keyboard is always powered.
        // Windows owns the Device Information Service and can also block other services.
        try
        {
            var service = await GattServiceProvider.CreateAsync(Uuid(0x180F));
            if (service.Error != BluetoothError.Success)
            {
                batteryError = service.Error.ToString();
                return;
            }

            var level = await service.ServiceProvider.Service.CreateCharacteristicAsync(Uuid(0x2A19),
                new GattLocalCharacteristicParameters
                {
                    CharacteristicProperties = Read,
                    ReadProtectionLevel = EncryptionRequired,
                    StaticValue = new byte[] { 100 }.AsBuffer()
                });
            if (level.Error != BluetoothError.Success)
            {
                batteryError = level.Error.ToString();
                return;
            }

            service.ServiceProvider.StartAdvertising(parameters);
            battery = service.ServiceProvider;
        }
        catch (Exception ex) when (ex is COMException or InvalidOperationException or UnauthorizedAccessException)
        {
            // Keep the HID service available when the adapter cannot publish both.
            batteryError = $"0x{ex.HResult:X8}";
        }
    }

    private static Guid Uuid(ushort id) => BluetoothUuidHelper.FromShortId(id);

    private static void Check(BluetoothError error, string operation)
    {
        if (error != BluetoothError.Success)
            throw new InvalidOperationException($"Cannot {operation} ({error}). Check the adapter, driver and Windows policy.");
    }

    private async Task<GattLocalCharacteristic> AddAsync(ushort id, GattCharacteristicProperties properties,
        byte[]? value = null)
    {
        var parameters = new GattLocalCharacteristicParameters
        {
            CharacteristicProperties = properties,
            ReadProtectionLevel = EncryptionRequired,
            WriteProtectionLevel = EncryptionRequired
        };
        if (value is not null)
            parameters.StaticValue = value.AsBuffer();
        var result = await provider!.Service.CreateCharacteristicAsync(Uuid(id), parameters);
        Check(result.Error, $"register HID characteristic {id:X4}");
        return result.Characteristic;
    }

    private async void HandleRead(GattReadRequestedEventArgs args, byte[] value)
    {
        var deferral = args.GetDeferral();
        try
        {
            var request = await args.GetRequestAsync();
            request?.RespondWithValue(value.AsBuffer());
        }
        catch (Exception)
        {
            requestFailed = true;
        }
        finally
        {
            deferral.Complete();
        }
    }

    private async void HandleWrite(GattWriteRequestedEventArgs args, bool protocol)
    {
        var deferral = args.GetDeferral();
        try
        {
            var request = await args.GetRequestAsync();
            if (request is null)
                return;
            if (request.Value.ToArray() is [byte value] && value <= 1)
            {
                if (protocol)
                    protocolMode = value;
                else
                    suspended = value == 0;
                Interlocked.Increment(ref revision);
            }
            if (request.Option == GattWriteOption.WriteWithResponse)
                request.Respond();
        }
        catch (Exception)
        {
            requestFailed = true;
        }
        finally
        {
            deferral.Complete();
        }
    }

    private static bool IsAdvertising(GattServiceProviderAdvertisementStatus status) =>
        status is GattServiceProviderAdvertisementStatus.Started
        or GattServiceProviderAdvertisementStatus.StartedWithoutAllAdvertisementData;

    private void OnAdvertisementStatusChanged(GattServiceProvider sender,
        GattServiceProviderAdvertisementStatusChangedEventArgs args)
    {
        if (IsAdvertising(args.Status))
        {
            advertisingError = BluetoothError.Success;
            return;
        }
        if (args.Error != BluetoothError.Success)
            advertisingError = args.Error;
        Interlocked.Increment(ref revision);
    }

    private static string AdvertisingFailure(GattServiceProviderAdvertisementStatus status, BluetoothError error)
    {
        string reason = error == BluetoothError.Success ? status.ToString() : $"{status}, {error}";
        string tip = error switch
        {
            BluetoothError.RadioNotAvailable or BluetoothError.DisabledByUser => "Turn on Bluetooth in Windows.",
            BluetoothError.ResourceInUse => "Close other Bluetooth sharing apps and retry.",
            BluetoothError.DisabledByPolicy => "Windows policy blocks Bluetooth sharing.",
            BluetoothError.NotSupported or BluetoothError.TransportNotSupported => "Check adapter and driver support.",
            _ => "Check Bluetooth and retry."
        };
        return $"HID advertising failed ({reason}). {tip}";
    }

    private IEnumerable<string> Subscribers() => reports.Values.SelectMany(report => report.SubscribedClients)
        .Select(client => client.Session.DeviceId.Id);

    private string DiscoveryStatus()
    {
        var hidStatus = startup.State == AdvertisingState.Partial ? "partial" : "started";
        var batteryStatus = battery?.AdvertisementStatus switch
        {
            GattServiceProviderAdvertisementStatus.Started => "started",
            GattServiceProviderAdvertisementStatus.StartedWithoutAllAdvertisementData => "partial",
            null => batteryError ?? "unavailable",
            var status => status.ToString()
        };
        return $"{Environment.MachineName}  ·  HID {hidStatus}  ·  Battery {batteryStatus}  ·  No subscribers";
    }

    public async Task<string> RefreshAsync()
    {
        if (requestFailed)
            throw new InvalidOperationException("Bluetooth request failed. Restart Bluetooth sharing.");
        var status = provider!.AdvertisementStatus;
        switch (startup.Observe(IsAdvertising(status), advertisingTime.Elapsed,
            partial: status == GattServiceProviderAdvertisementStatus.StartedWithoutAllAdvertisementData))
        {
            case AdvertisingState.Starting:
                return "Starting Bluetooth advertising…";
            case AdvertisingState.Failed:
                throw new InvalidOperationException(AdvertisingFailure(status, advertisingError));
        }

        int snapshot = Revision;
        var ids = Subscribers().Distinct(StringComparer.Ordinal).Take(2).ToArray();
        if (ids.Length != 1)
        {
            ForgetTarget();
            if (ids.Length == 0)
            {
                suspended = false;
                protocolMode = 1;
                return DiscoveryStatus();
            }
            return "Multiple Bluetooth clients. Disconnect all but the mirrored phone.";
        }

        var device = await BluetoothLEDevice.FromIdAsync(ids[0]);
        if (provider is null || snapshot != Revision || device?.DeviceInformation.Pairing.IsPaired != true)
        {
            device?.Dispose();
            ForgetTarget();
            return "Waiting for a paired HID subscriber…";
        }
        if (!ReferenceEquals(phone, device))
            phone?.Dispose();
        phone = device;
        if (string.IsNullOrWhiteSpace(phone.Name))
        {
            ForgetTarget();
            return "Cannot identify the paired device. Check its Bluetooth name.";
        }
        if (suspended || protocolMode != 1)
        {
            ForgetTarget();
            return "The phone suspended HID or requested an unsupported protocol.";
        }
        Verified = new InputTarget(ids[0], snapshot);
        return $"Paired with {phone.Name}  ·  Confirm this is the mirrored phone.";
    }

    private GattSubscribedClient? Target(ReportId id, InputTarget expected)
    {
        if (provider == null || !IsAdvertising(provider.AdvertisementStatus) || requestFailed || suspended || protocolMode != 1 ||
            expected != Verified || phone == null ||
            !expected.Matches(Revision, phone.DeviceInformation.Pairing.IsPaired, Subscribers()))
            return null;

        var client = reports[id].SubscribedClients.FirstOrDefault(subscriber =>
            subscriber.Session.DeviceId.Id == expected.DeviceId && subscriber.Session.SessionStatus == GattSessionStatus.Active);
        return Revision == expected.Revision ? client : null;
    }

    public bool Ready(ReportId id, InputTarget expected)
    {
        try
        {
            return Target(id, expected) is not null;
        }
        catch (Exception ex) when (ex is COMException or InvalidOperationException or UnauthorizedAccessException)
        {
            // The adapter or subscriber can disappear while Windows enumerates sessions.
            requestFailed = true;
            return false;
        }
    }

    public async Task NotifyAsync(InputTarget expected, ReportId id, byte[] data)
    {
        var client = Target(id, expected)
            ?? throw new InvalidOperationException("Bluetooth subscription changed. Check the pairing.");
        var result = await reports[id].NotifyValueAsync(data.AsBuffer(), client);
        if (result.Status != GattCommunicationStatus.Success)
            throw new InvalidOperationException($"Bluetooth send failed ({result.Status}). Reconnect the phone.");
    }

    private void ForgetTarget()
    {
        Verified = null;
        phone?.Dispose();
        phone = null;
    }

    public void Dispose()
    {
        ForgetTarget();
        var service = provider;
        provider = null;
        var batteryService = battery;
        battery = null;
        if (service == null)
            return;
        try
        {
            service.AdvertisementStatusChanged -= OnAdvertisementStatusChanged;
            if (advertisingTime.IsRunning)
                service.StopAdvertising();
        }
        finally
        {
            batteryService?.StopAdvertising();
        }
    }
}
