using System.Security.Cryptography;
using Nearside.Core;

namespace Nearside.Tests;

public class ReportTests
{
    [Fact]
    public void MatchesIceScreenTouchV3LayoutCachedByIos()
    {
        Assert.Equal("9d2447f44df1dc363ebaf4f9dc620d57f64b7069618a0b1a73fce228dc4518a0",
            Convert.ToHexStringLower(SHA256.HashData(ReportMap.Descriptor)));
    }

    [Fact]
    public void TapLiftsAtSamePositionWithOneContact()
    {
        var tap = HidAction.Tap(new(5000, 10000));
        Assert.Equal(ReportId.Touch, tap.Id);
        Assert.Equal<byte>([1, 1, 0x88, 0x13, 0x10, 0x27, 0, 0, 0, 0, 0, 0, 1], tap.Press);
        Assert.NotNull(tap.Release);
        Assert.Equal<byte>([0, .. tap.Press[1..]], tap.Release);
    }

    [Fact]
    public void MouseDeltasSaturateAndButtonReleases()
    {
        Assert.Equal<byte>([0, 129, 127, 0], HidAction.Move(-300, 200).Press);
        Assert.Equal<byte>([1, 0, 0, 0], HidAction.Click().Press);
        Assert.Equal(new byte[4], HidAction.Click().Release);
    }

    [Theory]
    [InlineData('A', 4)]
    [InlineData('Z', 29)]
    [InlineData('0', 39)]
    [InlineData('1', 30)]
    [InlineData(8, 42)]
    [InlineData(0x25, 80)]
    public void ShiftAndKeyReleaseTogether(int key, byte usage)
    {
        var stroke = HidAction.Key(key, true)!;
        Assert.Equal<byte>([2, 0, usage, 0, 0, 0, 0, 0], stroke.Press);
        Assert.Equal(new byte[8], stroke.Release);
        Assert.Null(HidAction.Key(27, false));
    }
}
