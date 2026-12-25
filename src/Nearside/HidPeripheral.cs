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
    private GattServiceProvider? provider;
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

        provider.StartAdvertising(new GattServiceProviderAdvertisingParameters
        {
            IsConnectable = true,
            IsDiscoverable = true
        });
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

    private bool Advertising => provider?.AdvertisementStatus is GattServiceProviderAdvertisementStatus.Started
        or GattServiceProviderAdvertisementStatus.StartedWithoutAllAdvertisementData;

    private IEnumerable<string> Subscribers() => reports.Values.SelectMany(report => report.SubscribedClients)
        .Select(client => client.Session.DeviceId.Id);

    public async Task<string> RefreshAsync()
    {
        if (requestFailed)
            throw new InvalidOperationException("Bluetooth request failed. Restart Bluetooth sharing.");
        if (!Advertising)
        {
            if (provider?.AdvertisementStatus == GattServiceProviderAdvertisementStatus.Created)
                return "Starting Bluetooth advertising…";
            throw new InvalidOperationException("HID advertising stopped. Check Bluetooth and retry.");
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
            }
            return ids.Length == 0 ? $"Pair with {Environment.MachineName} in iPhone Bluetooth settings."
                : "Multiple Bluetooth clients. Disconnect all but the mirrored phone.";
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
        if (!Advertising || requestFailed || suspended || protocolMode != 1 ||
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
        if (service?.AdvertisementStatus is GattServiceProviderAdvertisementStatus.Started
            or GattServiceProviderAdvertisementStatus.StartedWithoutAllAdvertisementData)
            service.StopAdvertising();
    }
}
