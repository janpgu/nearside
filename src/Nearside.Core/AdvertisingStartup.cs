namespace Nearside.Core;

public enum AdvertisingState { Starting, Active, Failed, Partial }

public sealed class AdvertisingStartup
{
    public AdvertisingState State { get; private set; } = AdvertisingState.Starting;

    // Windows can briefly report Aborted before the first successful advertisement.
    // Once active, any loss of advertising ends this session without a grace period.
    public AdvertisingState Observe(bool advertising, TimeSpan elapsed, bool partial = false)
    {
        if (State == AdvertisingState.Failed)
            return State;

        if (advertising)
            State = partial ? AdvertisingState.Partial : AdvertisingState.Active;
        else if (State != AdvertisingState.Starting || elapsed >= TimeSpan.FromSeconds(3))
            State = AdvertisingState.Failed;

        return State;
    }
}
