using Nearside.Core;

namespace Nearside.Tests;

public class InputTargetTests
{
    [Fact]
    public void AllowsMultipleReportSubscriptionsFromOnePairedDevice()
    {
        var target = new InputTarget("phone", 7);
        Assert.True(target.Matches(7, true, ["phone", "phone", "phone"]));
    }

    [Fact]
    public void RejectsUnknownAmbiguousAndReconnectedClients()
    {
        var target = new InputTarget("phone", 7);
        Assert.False(target.Matches(7, false, ["phone"]));
        Assert.False(target.Matches(7, true, []));
        Assert.False(target.Matches(7, true, ["other"]));
        Assert.False(target.Matches(7, true, ["phone", "other"]));
        Assert.False(target.Matches(8, true, ["phone"]));
        Assert.False(new InputTarget("", 7).Matches(7, true, [""]));
    }
}
