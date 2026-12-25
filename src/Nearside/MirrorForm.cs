using System.Runtime.InteropServices;
using Nearside.Core;
using Orientation = Nearside.Core.Orientation;

namespace Nearside;

internal sealed class MirrorForm : Form
{
    private static readonly Color Surface = Color.FromArgb(29, 38, 48);
    private static readonly Color Accent = Color.FromArgb(13, 126, 116);
    private static readonly (string Label, Size? Portrait)[] ScreenRatios =
    [
        ("Full frame", null),
        ("9 × 19.5", new Size(18, 39)),
        ("9 × 16", new Size(9, 16)),
        ("11 × 16", new Size(11, 16))
    ];

    private readonly Button attach = Button("Attach UxPlay");
    private readonly Button bluetooth = Button("Start Bluetooth");
    private readonly Button enable = Button("Enable input");
    private readonly ComboBox rotation = Choice("Phone orientation", "Portrait", "Top left", "Top right", "Upside down");
    private readonly ComboBox shape = Choice("Screen ratio", [.. ScreenRatios.Select(ratio => ratio.Label)]);
    private readonly ComboBox mode = Choice("Input method", "Zoom tap", "Pointer");
    private readonly Label connection = Status("Bluetooth sharing is off.");
    private readonly Label guidance = Status("Use Full frame unless UxPlay adds black bars around the picture.");
    private readonly System.Windows.Forms.Timer timer = new() { Interval = 750 };
    private UxPlayMirror? mirror;
    private HidPeripheral? hid;
    private InputSession? input;
    private Point? lastPointer;
    private InputTarget? displayedTarget;
    private bool keyboardReady;
    private bool refreshing;
    private bool closing;
    private string hint = "Start UxPlay and select it in Control Center → Screen Mirroring.\nThen choose Attach UxPlay above.";

    private bool Armed => input?.Enabled == true;
    private bool HasFocus => !closing && WindowState != FormWindowState.Minimized &&
        ContainsFocus && UxPlayMirror.GetForegroundWindow() == Handle;
    private ReportId PointerReport => mode.SelectedIndex == 0 ? ReportId.Touch : ReportId.Mouse;
    private Orientation Rotation => (Orientation)rotation.SelectedIndex;
    private Rectangle Canvas => new(0, Px(66), ClientSize.Width, ClientSize.Height - Px(184));
    private Rectangle Picture => mirror is null ? Rectangle.Empty :
        Geometry.Picture(mirror.Preview, ScreenRatios[shape.SelectedIndex].Portrait, Rotation);

    public MirrorForm()
    {
        Text = "Nearside";
        AutoScaleMode = AutoScaleMode.None;
        BackColor = Color.FromArgb(12, 17, 23);
        ForeColor = Color.White;
        Font = new Font("Segoe UI", 10);
        StartPosition = FormStartPosition.CenterScreen;
        DoubleBuffered = true;
        Controls.AddRange([attach, rotation, shape, mode, bluetooth, enable, connection, guidance]);
        MinimumSize = new(Px(590), Px(480));
        ClientSize = new(Px(620), Math.Min(Px(840), Screen.PrimaryScreen!.WorkingArea.Height - Px(70)));
        PlaceControls();

        attach.Click += (_, _) => ToggleMirror();
        bluetooth.Click += async (_, _) => await ToggleBluetoothAsync();
        enable.Click += (_, _) => ToggleInput();
        mode.SelectedIndexChanged += (_, _) => UpdateControls();
        Deactivate += (_, _) => Disarm();
        Resize += (_, _) =>
        {
            Disarm();
            if (WindowState != FormWindowState.Minimized)
                PlaceControls();
        };
        timer.Tick += async (_, _) => await RefreshAsync();
        timer.Start();
        UpdateControls();
    }

    private static Label Status(string text) => new()
    {
        Text = text,
        AutoEllipsis = true,
        UseMnemonic = false,
        TextAlign = ContentAlignment.MiddleLeft,
        ForeColor = Color.FromArgb(190, 207, 220)
    };

    private static Button Button(string text) => new()
    {
        Text = text,
        FlatStyle = FlatStyle.Flat,
        FlatAppearance = { BorderSize = 0 },
        ForeColor = Color.White,
        BackColor = Surface,
        Cursor = Cursors.Hand
    };

    private static ComboBox Choice(string name, params string[] items)
    {
        var box = new ComboBox
        {
            DropDownStyle = ComboBoxStyle.DropDownList,
            FlatStyle = FlatStyle.Flat,
            BackColor = Surface,
            ForeColor = Color.White,
            AccessibleName = name
        };
        box.Items.AddRange(items);
        box.SelectedIndex = 0;
        return box;
    }

    private int Px(int units) => LogicalToDeviceUnits(units);

    private void PlaceControls()
    {
        int pad = Px(16);
        int width = ClientSize.Width - 2 * pad;
        attach.SetBounds(pad, pad, Px(148), Px(36));
        mode.SetBounds(ClientSize.Width - pad - Px(116), Px(20), Px(116), Px(30));
        shape.SetBounds(mode.Left - Px(112), Px(20), Px(102), Px(30));
        rotation.SetBounds(shape.Left - Px(142), Px(20), Px(132), Px(30));
        connection.SetBounds(pad, Canvas.Bottom + Px(5), width, Px(25));
        guidance.SetBounds(pad, connection.Bottom, width, Px(25));
        bluetooth.SetBounds(pad, guidance.Bottom + Px(9), Px(175), Px(38));
        enable.SetBounds(ClientSize.Width - pad - Px(190), bluetooth.Top, Px(190), Px(38));
        if (mirror != null)
        {
            try
            {
                mirror.Layout(Canvas);
            }
            catch (Exception ex)
            {
                Detach(Describe(ex));
            }
        }
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        if (mirror is null)
            TextRenderer.DrawText(e.Graphics, hint, Font, Canvas, ForeColor,
                TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.WordBreak);
    }

    private void ToggleMirror()
    {
        if (mirror != null)
        {
            Detach("The receiver is still running. Choose Attach UxPlay to view it again.");
            return;
        }

        try
        {
            mirror = new UxPlayMirror();
            mirror.Attach(Handle);
            mirror.Layout(Canvas);
            attach.Text = "Detach";
            Invalidate();
            UpdateControls();
        }
        catch (Exception ex)
        {
            Detach(Describe(ex));
        }
    }

    private void Detach(string message)
    {
        mirror?.Dispose();
        mirror = null;
        hint = message;
        attach.Text = "Attach UxPlay";
        Disarm();
        Invalidate();
    }

    private async Task ToggleBluetoothAsync()
    {
        if (hid != null)
        {
            StopBluetooth("Bluetooth sharing is off.");
            return;
        }

        bluetooth.Enabled = false;
        connection.Text = "Checking Bluetooth LE peripheral support…";
        var service = new HidPeripheral();
        try
        {
            await service.StartAsync();
            if (closing)
            {
                service.Dispose();
                return;
            }
            hid = service;
            bluetooth.Text = "Stop Bluetooth";
            await RefreshAsync();
        }
        catch (Exception ex)
        {
            service.Dispose();
            connection.Text = Describe(ex);
        }
        finally
        {
            bluetooth.Enabled = true;
        }
    }

    private void StopBluetooth(string message)
    {
        var service = hid;
        hid = null;
        displayedTarget = null;
        Disarm();
        bluetooth.Text = "Start Bluetooth";
        connection.Text = message;
        try
        {
            service?.Dispose();
        }
        catch (Exception ex)
        {
            guidance.Text = $"Could not stop Bluetooth sharing (0x{ex.HResult:X8}). Close Nearside.";
        }
    }

    private async Task RefreshAsync()
    {
        if (mirror?.Current == false)
            Detach("UxPlay changed, closed or minimized. Restore the video and attach again.");
        if (hid is not { } service || refreshing)
            return;

        refreshing = true;
        try
        {
            if (Armed && displayedTarget?.Revision != service.Revision)
                Disarm();
            string status = await service.RefreshAsync();
            if (service != hid)
                return;
            connection.Text = status;
            if (Armed && (displayedTarget == null || service.Verified != displayedTarget ||
                !service.Ready(PointerReport, displayedTarget)))
                Disarm();
            displayedTarget = service.Verified;
            if (displayedTarget != null && !service.Ready(PointerReport, displayedTarget))
                connection.Text = $"Waiting for the {PointerReport} subscription. Check iPhone accessibility settings.";
            UpdateControls();
        }
        catch (Exception ex)
        {
            if (service == hid)
                StopBluetooth(Describe(ex));
        }
        finally
        {
            refreshing = false;
        }
    }

    private void UpdateControls()
    {
        enable.Enabled = Armed || (input?.Busy != true && mirror?.Current == true &&
            displayedTarget != null && hid?.Ready(PointerReport, displayedTarget) == true);
        enable.BackColor = Armed ? Color.FromArgb(159, 63, 47) : Accent;
        enable.Text = Armed ? "Disable input  ·  Esc" : "Enable input";
        rotation.Enabled = shape.Enabled = mode.Enabled = !Armed;
        keyboardReady = Armed && displayedTarget != null && hid?.Ready(ReportId.Keyboard, displayedTarget) == true;
        if (Armed)
        {
            var keys = keyboardReady ? "Keyboard on" : "No keyboard subscription";
            guidance.Text = $"{keys}  ·  {(PointerReport == ReportId.Touch ? "Click to tap with Zoom at 1×." : "Move and click the AssistiveTouch pointer.")}";
        }
    }

    private void ToggleInput()
    {
        if (Armed)
        {
            Disarm();
            return;
        }
        if (displayedTarget is not { } target || hid is not { } service || !HasFocus || mirror?.Current != true ||
            input?.Busy == true || !service.Ready(PointerReport, target))
            return;

        input = new InputSession(() => HasFocus && mirror?.Current == true,
            id => service.Ready(id, target), (id, data) => service.NotifyAsync(target, id, data));
        UpdateControls();
    }

    private void Disarm()
    {
        input?.Stop();
        lastPointer = null;
        guidance.Text = "Input off  ·  Check the mirror, phone name, orientation and ratio.";
        UpdateControls();
    }

    private async void Send(HidAction action)
    {
        if (input is not { Enabled: true } session)
            return;
        try
        {
            await session.SendAsync(action);
            if (!session.Enabled && !closing)
                Disarm();
        }
        catch (Exception ex)
        {
            Disarm();
            guidance.Text = Describe(ex);
        }
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (!Armed || e.Button != MouseButtons.Left || Geometry.Map(e.Location, Picture, Rotation) is not { } point)
            return;
        Send(PointerReport == ReportId.Touch ? HidAction.Tap(point) : HidAction.Click());
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (!Armed || PointerReport != ReportId.Mouse || !Picture.Contains(e.Location))
        {
            lastPointer = null;
            return;
        }
        if (lastPointer is { } previous && previous != e.Location)
            Send(HidAction.Move(e.X - previous.X, e.Y - previous.Y));
        lastPointer = e.Location;
    }

    protected override void OnMouseLeave(EventArgs e)
    {
        lastPointer = null;
        base.OnMouseLeave(e);
    }

    protected override bool ProcessCmdKey(ref Message msg, Keys keyData)
    {
        if (Armed && (keyData & Keys.KeyCode) == Keys.Escape)
        {
            Disarm();
            return true;
        }
        if (Armed && (keyData & (Keys.Control | Keys.Alt)) == 0 &&
            GetKeyState((int)Keys.LWin) >= 0 && GetKeyState((int)Keys.RWin) >= 0 &&
            HidAction.Key((int)(keyData & Keys.KeyCode), keyData.HasFlag(Keys.Shift)) is { } key)
        {
            if (keyboardReady)
                Send(key);
            return true;
        }
        return base.ProcessCmdKey(ref msg, keyData);
    }

    [DllImport("user32.dll")]
    private static extern short GetKeyState(int virtualKey);

    private static string Describe(Exception error) => error is InvalidOperationException
        ? error.Message : $"Windows error 0x{error.HResult:X8}. Check Bluetooth and the receiver window.";

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        closing = true;
        timer.Dispose();
        StopBluetooth("Bluetooth sharing is off.");
        mirror?.Dispose();
        base.OnFormClosing(e);
    }
}
