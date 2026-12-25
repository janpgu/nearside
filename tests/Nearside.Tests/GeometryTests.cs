using System.Drawing;
using Nearside.Core;

namespace Nearside.Tests;

public class GeometryTests
{
    [Fact]
    public void ExcludesBothSetsOfBarsAndWindowChrome()
    {
        var preview = Geometry.Fit(new Rectangle(20, 90, 800, 600), new Size(1600, 900));
        Assert.Equal(new Rectangle(20, 165, 800, 450), preview);
        var picture = Geometry.Picture(preview, new Size(400, 900), Orientation.Portrait);
        Assert.Equal(new Rectangle(320, 165, 200, 450), picture);
        foreach (var p in new Point[] { new(319, 200), new(520, 200), new(350, 164), new(350, 615) })
            Assert.Null(Geometry.Map(p, picture, Orientation.Portrait));
        Assert.Equal(new TouchPoint(10000, 10000), Geometry.Map(new(519, 614), picture, Orientation.Portrait));
    }

    [Theory]
    [InlineData(Orientation.Portrait, 2000, 3000)]
    [InlineData(Orientation.TopLeft, 7000, 2000)]
    [InlineData(Orientation.TopRight, 3000, 8000)]
    [InlineData(Orientation.UpsideDown, 8000, 7000)]
    public void MapsIntoPortraitAxes(Orientation orientation, int x, int y)
    {
        Assert.Equal(new TouchPoint((ushort)x, (ushort)y),
            Geometry.Map(new(25, 40), new(5, 10, 101, 101), orientation));
    }

    [Fact]
    public void LandscapeSwapsDimensionsAndEmptyWindowsCannotTap()
    {
        Assert.Equal(new Rectangle(0, 50, 200, 100),
            Geometry.Picture(new(0, 0, 200, 200), new(50, 100), Orientation.TopRight));
        Assert.Null(Geometry.Map(default, Geometry.Fit(default, new(1, 1)), Orientation.Portrait));
        Assert.Null(Geometry.Map(default, new(0, 0, 1, 1), Orientation.Portrait));
    }
}
