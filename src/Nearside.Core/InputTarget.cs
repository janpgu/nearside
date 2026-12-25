namespace Nearside.Core;

// A reconnect invalidates permission even if the device has the same ID and name.
public sealed record InputTarget(string DeviceId, int Revision)
{
    public bool Matches(int revision, bool paired, IEnumerable<string> subscribers)
    {
        if (!paired || revision != Revision || string.IsNullOrWhiteSpace(DeviceId))
            return false;

        bool found = false;
        foreach (var id in subscribers)
        {
            if (id != DeviceId)
                return false;
            found = true;
        }
        return found;
    }
}
