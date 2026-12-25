using System.Drawing;

namespace Nearside.Core;

public enum Orientation { Portrait, TopLeft, TopRight, UpsideDown }

public readonly record struct TouchPoint(ushort X, ushort Y);

public static class Geometry
{
    public static Rectangle Fit(Rectangle area, Size content)
    {
        if (area.Width <= 0 || area.Height <= 0 || content.Width <= 0 || content.Height <= 0)
            return Rectangle.Empty;

        double scale = Math.Min((double)area.Width / content.Width, (double)area.Height / content.Height);
        int width = (int)Math.Round(content.Width * scale);
        int height = (int)Math.Round(content.Height * scale);
        return new(area.X + (area.Width - width) / 2, area.Y + (area.Height - height) / 2, width, height);
    }

    // The preview already excludes Nearside's margins. Only fit a second time
    // when the user specifies a ratio to exclude bars inside UxPlay itself.
    public static Rectangle Picture(Rectangle preview, Size? portrait, Orientation orientation)
    {
        if (portrait is not { } size)
            return preview;

        return Fit(preview, orientation is Orientation.TopLeft or Orientation.TopRight
            ? new Size(size.Height, size.Width) : size);
    }

    public static TouchPoint? Map(Point click, Rectangle picture, Orientation orientation)
    {
        if (!picture.Contains(click) || picture.Width < 2 || picture.Height < 2)
            return null;

        double u = (double)(click.X - picture.X) / (picture.Width - 1);
        double v = (double)(click.Y - picture.Y) / (picture.Height - 1);
        var (x, y) = orientation switch
        {
            Orientation.Portrait => (u, v),
            Orientation.TopLeft => (1 - v, u),
            Orientation.TopRight => (v, 1 - u),
            Orientation.UpsideDown => (1 - u, 1 - v),
            _ => throw new ArgumentOutOfRangeException(nameof(orientation))
        };
        return new((ushort)Math.Round(x * ReportMap.AxisMax), (ushort)Math.Round(y * ReportMap.AxisMax));
    }
}
