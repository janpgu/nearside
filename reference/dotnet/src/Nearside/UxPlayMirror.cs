using System.Diagnostics;
using System.Runtime.InteropServices;
using Nearside.Core;

namespace Nearside;

// DWM composites UxPlay's client area directly into our top-level window.
internal sealed class UxPlayMirror : IDisposable
{
    private nint source;
    private uint processId;
    private nint thumbnail;
    private Size sourceSize;
    public Rectangle Preview { get; private set; }

    public bool Current => thumbnail != 0 && IsWindowVisible(source) && !IsIconic(source)
        && GetWindowThreadProcessId(source, out var owner) != 0 && owner == processId
        && GetClientRect(source, out var rect) && rect.Size == sourceSize;

    public void Attach(nint destination)
    {
        var processes = Process.GetProcessesByName("uxplay");
        try
        {
            if (processes.Length != 1)
                throw new InvalidOperationException(processes.Length == 0
                    ? "Start UxPlay, then choose Screen Mirroring in Control Center."
                    : "Run just one UxPlay receiver.");
            var process = processes[0];
            source = process.MainWindowHandle;
            processId = (uint)process.Id;
            if (source == 0 || !IsWindowVisible(source) || IsIconic(source))
                throw new InvalidOperationException("Start mirroring and keep the UxPlay video window restored.");

            Marshal.ThrowExceptionForHR(DwmRegisterThumbnail(destination, source, out thumbnail));
        }
        finally
        {
            foreach (var process in processes)
                process.Dispose();
        }
    }

    public void Layout(Rectangle area)
    {
        if (!GetClientRect(source, out var rect) || rect.Right <= 0 || rect.Bottom <= 0 || IsIconic(source))
            throw new InvalidOperationException("Restore UxPlay and reconnect the mirror.");
        sourceSize = rect.Size;
        Preview = Geometry.Fit(area, sourceSize);
        var properties = new ThumbnailProperties
        {
            Flags = 0x01 | 0x08 | 0x10, // destination, visible, source client area only
            Destination = new Rect(Preview.Left, Preview.Top, Preview.Right, Preview.Bottom),
            Visible = 1,
            ClientOnly = 1
        };
        Marshal.ThrowExceptionForHR(DwmUpdateThumbnailProperties(thumbnail, ref properties));
    }

    public void Dispose()
    {
        if (thumbnail != 0)
        {
            DwmUnregisterThumbnail(thumbnail);
            thumbnail = 0;
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private readonly record struct Rect(int Left, int Top, int Right, int Bottom)
    {
        public Size Size => new(Right - Left, Bottom - Top);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ThumbnailProperties
    {
        public uint Flags;
        public Rect Destination;
        public Rect Source;
        public byte Opacity;
        public int Visible;
        public int ClientOnly;
    }

    [DllImport("dwmapi.dll")]
    private static extern int DwmRegisterThumbnail(nint destination, nint source, out nint thumbnail);

    [DllImport("dwmapi.dll")]
    private static extern int DwmUpdateThumbnailProperties(nint thumbnail, ref ThumbnailProperties properties);

    [DllImport("dwmapi.dll")]
    private static extern int DwmUnregisterThumbnail(nint thumbnail);

    [DllImport("user32.dll")]
    private static extern bool GetClientRect(nint window, out Rect rect);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(nint window, out uint processId);

    [DllImport("user32.dll")]
    private static extern bool IsIconic(nint window);

    [DllImport("user32.dll")]
    private static extern bool IsWindowVisible(nint window);

    [DllImport("user32.dll")]
    public static extern nint GetForegroundWindow();
}
