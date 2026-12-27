using System.Drawing;
using Nearside.Core;

namespace Nearside.Tests;

public class GeometryTests
{
    // Measured Calculator button centers in a 731 x 1064 UxPlay preview.
    [Theory]
    [InlineData(139, 652, 1192, 4995)]  // 7
    [InlineData(418, 652, 5014, 4995)]  // 9
    [InlineData(696, 652, 8822, 4995)]  // divide
    [InlineData(557, 792, 6918, 6312)]  // clear
    [InlineData(278, 932, 3096, 7629)]  // 2
    [InlineData(696, 1071, 8822, 8937)] // plus
    public void FullFrameMapsCalculatorAcrossItsEntireWidth(int x, int y, ushort expectedX, ushort expectedY)
    {
        var preview = Geometry.Fit(new Rectangle(30, 121, 775, 1064), new Size(1398, 2034));
        Assert.Equal(new Rectangle(52, 121, 731, 1064), preview);
        var picture = Geometry.Picture(preview, null, Orientation.Portrait);
        Assert.Equal(new TouchPoint(expectedX, expectedY), Geometry.Map(new(x, y), picture, Orientation.Portrait));
    }

    [Theory]
    [InlineData(Orientation.Portrait)]
    [InlineData(Orientation.TopLeft)]
    [InlineData(Orientation.TopRight)]
    [InlineData(Orientation.UpsideDown)]
    public void FullFrameKeepsTheRenderedBoundsAfterResizeAndRotation(Orientation rotation)
    {
        var source = rotation is Orientation.TopLeft or Orientation.TopRight ? new Size(16, 11) : new Size(11, 16);
        foreach (var canvas in new Rectangle[] { new(0, 66, 620, 656), new(0, 82, 775, 1064) })
        {
            var preview = Geometry.Fit(canvas, source);
            var picture = Geometry.Picture(preview, null, rotation);
            Assert.Equal(preview, picture);
            Assert.NotNull(Geometry.Map(preview.Location, picture, rotation));
            Assert.NotNull(Geometry.Map(new(preview.Right - 1, preview.Bottom - 1), picture, rotation));
            Assert.Null(Geometry.Map(new(preview.Left - 1, preview.Top), picture, rotation));
            Assert.Null(Geometry.Map(new(preview.Right, preview.Top), picture, rotation));
            Assert.Null(Geometry.Map(new(preview.Left, preview.Top - 1), picture, rotation));
            Assert.Null(Geometry.Map(new(preview.Left, preview.Bottom), picture, rotation));
        }
    }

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
