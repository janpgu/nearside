using Nearside.Core;

namespace Nearside.Tests;

public class AdvertisingStartupTests
{
    [Fact]
    public void TransientFailureDoesNotCancelStartup()
    {
        var startup = new AdvertisingStartup();
        Assert.Equal(AdvertisingState.Starting, startup.Observe(false, TimeSpan.Zero));
        Assert.Equal(AdvertisingState.Starting, startup.Observe(false, TimeSpan.FromMilliseconds(750)));
        Assert.Equal(AdvertisingState.Active, startup.Observe(true, TimeSpan.FromSeconds(1.5)));
        Assert.Equal(AdvertisingState.Active, startup.Observe(true, TimeSpan.FromSeconds(10)));
    }

    [Fact]
    public void PersistentFailureTimesOutAndRequiresAnExplicitRestart()
    {
        var startup = new AdvertisingStartup();
        Assert.Equal(AdvertisingState.Starting, startup.Observe(false, TimeSpan.FromMilliseconds(2999)));
        Assert.Equal(AdvertisingState.Failed, startup.Observe(false, TimeSpan.FromSeconds(3)));
        Assert.Equal(AdvertisingState.Failed, startup.Observe(true, TimeSpan.FromSeconds(4)));
        Assert.Equal(AdvertisingState.Active, new AdvertisingStartup().Observe(true, TimeSpan.Zero));
    }

    [Fact]
    public void AdvertisingLossAfterSuccessFailsImmediately()
    {
        var startup = new AdvertisingStartup();
        Assert.Equal(AdvertisingState.Active, startup.Observe(true, TimeSpan.Zero));
        Assert.Equal(AdvertisingState.Failed, startup.Observe(false, TimeSpan.FromMilliseconds(100)));
    }
}
