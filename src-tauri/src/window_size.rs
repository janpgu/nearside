use nearside::{
    geometry::Rect,
    sizing::{Frame, Placement, Sizing},
};
use std::{
    cell::{Cell, RefCell},
    fs,
    mem::size_of,
    path::PathBuf,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromRect,
        MonitorFromWindow,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_RAW_DPI},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[derive(Clone, serde::Serialize)]
pub struct Monitor {
    pub id: String,
    pub ppi: Option<u32>,
}

pub fn monitor(hwnd: HWND) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: No pointers are passed and Windows validates hwnd.
    let handle = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    // SAFETY: cbSize announces the MONITORINFOEXW behind the pointer, and info
    // outlives the call. A disconnected monitor makes it fail.
    unsafe {
        GetMonitorInfoW(handle, std::ptr::from_mut(&mut info).cast())
            .ok()
            .ok()?;
    }
    let name = String::from_utf16_lossy(&info.szDevice);
    let bounds = rect(info.monitorInfo.rcMonitor);
    let id = format!(
        "{}-{}x{}",
        name.trim_end_matches('\0'),
        bounds.width,
        bounds.height
    );
    // Raw density is an estimate from the monitor. Windows UI scale is
    // unrelated to physical size, so allow a user-calibrated value per display.
    let (mut x, mut y) = (0, 0);
    // SAFETY: x and y are live, writable u32 values. An invalid monitor returns an error.
    let ppi = unsafe { GetDpiForMonitor(handle, MDT_RAW_DPI, &mut x, &mut y) }
        .ok()
        .filter(|_| (30..=600).contains(&x))
        .map(|_| x);
    Some(Monitor { id, ppi })
}

#[derive(Clone)]
struct Live {
    device: String,
    frame: Frame,
    previous_size: (i32, i32),
    normal: Option<Rect>,
}

// Nearside has one top-level window. The subclass and all size changes run
// on its owning thread, with no locks held across synchronous window messages.
type PowerHandler = Box<dyn Fn(bool)>;
thread_local! {
    static POWER: std::cell::RefCell<Option<PowerHandler>> = const { std::cell::RefCell::new(None) };
    static LIVE: RefCell<Option<Live>> = const { RefCell::new(None) };
    static PLACEMENT: RefCell<Placement> = RefCell::new(Placement::default());
    static MOVING: Cell<bool> = const { Cell::new(false) };
    static PENDING_FRAME: Cell<Option<(Frame,String)>> = const { Cell::new(None) };
    static DRAG_RESIZE: Cell<bool> = const { Cell::new(false) };
}

fn rect(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

fn bounds(hwnd: HWND, frame: Frame) -> Option<(Rect, Sizing)> {
    let mut outer = RECT::default();
    let mut client = RECT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: The rectangles and monitor, whose cbSize is set, are live locals of the
    // expected types. Closed windows and monitors return errors.
    unsafe {
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut client).ok()?;
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(handle, &mut monitor).ok().ok()?;
    }
    let outer = rect(outer);
    let work = rect(monitor.rcWork);
    // SAFETY: No pointers are passed. Windows returns 0 for an invalid window, checked below.
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    if dpi == 0 || work.width <= 0 || work.height <= 0 {
        return None;
    }
    let px = |logical: i32| (logical * dpi + 48) / 96;
    Some((
        outer,
        Sizing {
            frame,
            borders: (outer.width - client.right, outer.height - client.bottom),
            minimum_client: (px(220), px(320)),
            work,
        },
    ))
}

fn preferences_path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Nearside/window.json"))
}

fn save(placement: &Placement) {
    let Some(path) = preferences_path() else {
        return;
    };
    let result = fs::create_dir_all(path.parent().unwrap())
        .and_then(|_| nearside::storage::write_json(&path, placement));
    if result.is_err() {
        eprintln!("Could not save window preferences.");
    }
}

fn remember(hwnd: HWND) {
    // SAFETY: These only query window state and return false for an invalid window.
    if unsafe { IsIconic(hwnd).as_bool() || IsZoomed(hwnd).as_bool() } {
        return;
    }
    if let Some(live) = LIVE.with_borrow(Clone::clone) {
        if live.frame.floating {
            return;
        }
        let Some((current, sizing)) = bounds(hwnd, live.frame) else {
            return;
        };
        PLACEMENT.with_borrow_mut(|saved| {
            saved.mirror = Some(current);
            if DRAG_RESIZE.get() {
                saved.remember_scale(&live.device, sizing.zoom(current));
            }
            save(saved);
        });
    } else {
        let mut r = RECT::default();
        // SAFETY: r is a live, writable RECT. A closed window returns an error.
        if unsafe { GetWindowRect(hwnd, &mut r) }.is_err() {
            return;
        }
        PLACEMENT.with_borrow_mut(|saved| {
            saved.home = Some(rect(r));
            saved.mirror = None;
            save(saved);
        });
    }
}

fn restore_home(hwnd: HWND, saved: &Placement) -> windows::core::Result<()> {
    let Some(anchor) = saved.mirror.or(saved.home) else {
        return Ok(());
    };
    let region = RECT {
        left: anchor.x,
        top: anchor.y,
        right: anchor.x + anchor.width,
        bottom: anchor.y + anchor.height,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut current = RECT::default();
    // SAFETY: Every pointer refers to a live local of the expected type and info.cbSize
    // is set. Windows validates both handles.
    unsafe {
        let monitor = MonitorFromRect(&region, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).ok()?;
        GetWindowRect(hwnd, &mut current)?;
    }
    let home = saved.home.unwrap_or(rect(current));
    let target = rect(info.rcWork).centered(anchor, (home.width, home.height));
    // SAFETY: No pointers are passed. This runs on the thread that owns hwnd, before
    // the subclass is installed.
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            target.x,
            target.y,
            target.width,
            target.height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        )
    }
}

// SAFETY: Only comctl32 may call this, on the thread that owns hwnd, with the
// arguments of a real window message.
unsafe extern "system" fn sizing_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_ENTERSIZEMOVE => {
            MOVING.set(true);
            DRAG_RESIZE.set(false);
        }
        WM_EXITSIZEMOVE => {
            MOVING.set(false);
            remember(hwnd);
            if let Some(frame) = PENDING_FRAME.take()
                && update(hwnd, Some(frame), false).is_err()
            {
                eprintln!("Could not refit the mirror after moving.");
            }
        }
        WM_SIZING if l.0 != 0 => {
            DRAG_RESIZE.set(true);
            if let Some(frame) = LIVE.with_borrow(|live| live.as_ref().map(|s| s.frame))
                && let Some((current, sizing)) = bounds(hwnd, frame)
            {
                // SAFETY: WM_SIZING supplies a writable screen-space RECT for this call, and
                // l is non-null. Nothing else accesses it while the message is handled.
                let proposal = unsafe { &mut *(l.0 as *mut RECT) };
                let next = sizing.drag(current, rect(*proposal), w.0 as u32);
                *proposal = RECT {
                    left: next.x,
                    top: next.y,
                    right: next.x + next.width,
                    bottom: next.y + next.height,
                };
                return LRESULT(1);
            }
        }
        WM_POWERBROADCAST if matches!(w.0 as u32, PBT_APMSUSPEND | PBT_APMRESUMEAUTOMATIC) => {
            POWER.with_borrow(|callback| {
                if let Some(callback) = callback {
                    callback(w.0 as u32 == PBT_APMRESUMEAUTOMATIC);
                }
            });
        }
        WM_NCDESTROY => {
            POWER.take();
            LIVE.set(None);
            // SAFETY: This is the owning thread, and id is the one comctl32 stored for this
            // procedure. DefSubclassProc below stays valid during the removal.
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(sizing_proc), id) };
        }
        _ => {}
    }
    // SAFETY: Called inside the subclass procedure with its own, unchanged arguments.
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

pub fn install(hwnd: HWND, power: impl Fn(bool) + 'static) -> windows::core::Result<()> {
    POWER.set(Some(Box::new(power)));
    use windows::Win32::Graphics::Dwm::{
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
    };
    // Ask Windows to retain rounded corners even without the title bar.
    // The compositor can decline this hint, e.g. on a remote desktop.
    let corners = DWMWCP_ROUND;
    // SAFETY: The pointer and size describe corners, which outlives the call and has the
    // type this attribute expects.
    if unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&corners).cast(),
            size_of_val(&corners) as u32,
        )
    }
    .is_err()
    {
        eprintln!("Windows could not apply the mirror corner preference.");
    }
    if let Some(data) = preferences_path().and_then(|p| fs::read(p).ok()) {
        let saved = Placement::decode(&data);
        if restore_home(hwnd, &saved).is_err() {
            eprintln!("Could not restore the last window position.");
        }
        PLACEMENT.set(saved);
    }
    // SAFETY: setup calls this on the thread that owns hwnd. sizing_proc has the required
    // signature, keeps its state in that thread's statics and removes itself on destroy.
    unsafe { SetWindowSubclass(hwnd, Some(sizing_proc), 1, 0).ok() }
}

pub fn update(hwnd: HWND, picture: Option<(Frame, String)>, reset: bool) -> Result<(), String> {
    // Don't fight Windows' interactive move loop as the DPI or phone view changes.
    if MOVING.get() && picture.is_some() && !reset {
        PENDING_FRAME.set(picture);
        return Ok(());
    }
    PENDING_FRAME.set(None);
    let frame = picture.as_ref().map(|(frame, _)| *frame);
    let previous = LIVE.with_borrow(Clone::clone);
    let Some(source) = frame.or_else(|| previous.as_ref().map(|s| s.frame)) else {
        return Ok(());
    };
    // SAFETY: This only queries window state and returns false for an invalid window.
    if unsafe { IsIconic(hwnd) }.as_bool() {
        if frame.is_none() {
            LIVE.set(None);
        }
        return Ok(());
    }
    // SAFETY: This only queries window state and returns false for an invalid window.
    if (reset || frame.is_some_and(|f| f.floating)) && unsafe { IsZoomed(hwnd) }.as_bool() {
        // SAFETY: No pointers are passed and Windows validates hwnd. No RefCell is borrowed
        // while this re-enters sizing_proc.
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
    let (current, sizing) = bounds(hwnd, source).ok_or("Cannot measure the Nearside window.")?;
    let previous_size = previous
        .as_ref()
        .map_or((current.width, current.height), |s| s.previous_size);
    let normal = previous.as_ref().and_then(|s| s.normal).unwrap_or(current);
    LIVE.set(picture.as_ref().map(|(frame, device)| Live {
        device: device.clone(),
        normal: frame.floating.then_some(normal),
        frame: *frame,
        previous_size,
    }));
    // SAFETY: This only queries window state and returns false for an invalid window.
    if unsafe { IsZoomed(hwnd) }.as_bool() {
        return Ok(());
    }
    let target = match picture {
        Some((frame, _)) if frame.floating => {
            sizing.floating(previous.filter(|p| p.frame.floating).map(|_| current))
        }
        Some((_, device)) => PLACEMENT.with_borrow_mut(|saved| {
            let (zoom, changed) = saved.scale(&device, reset);
            if changed {
                save(saved);
            }
            let anchor = if previous.is_none() {
                saved.mirror.unwrap_or(current)
            } else {
                normal
            };
            sizing.scaled(anchor, zoom)
        }),
        None => sizing.work.centered(normal, previous_size),
    };
    if target != current {
        // SAFETY: No pointers are passed and Windows validates hwnd. No RefCell is borrowed
        // while this re-enters sizing_proc.
        unsafe {
            SetWindowPos(
                hwnd,
                None,
                target.x,
                target.y,
                target.width,
                target.height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        }
        .map_err(|e| format!("Cannot size the mirror: {e}"))?;
    }
    Ok(())
}

pub fn cross_edge(
    hwnd: HWND,
    tracker: &mut nearside::edge::Crossing,
    side: nearside::edge::Edge,
    mut picture: Rect,
    still_active: impl FnOnce() -> bool,
) -> windows::core::Result<()> {
    use windows::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen};
    let mut origin = POINT::default();
    let mut cursor = POINT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut gui = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Every pointer refers to a live local of the expected type, with cbSize set
    // where required. The handles are only compared or validated by Windows.
    unsafe {
        GetGUIThreadInfo(0, &mut gui)?;
        if gui.hwndActive != hwnd
            || !gui.hwndCapture.is_invalid()
            || !gui.hwndMenuOwner.is_invalid()
            || !gui.hwndMoveSize.is_invalid()
        {
            *tracker = Default::default();
            return Ok(());
        }
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
        ClientToScreen(hwnd, &mut origin).ok()?;
        picture.x += origin.x;
        picture.y += origin.y;
        GetCursorPos(&mut cursor)?;
        let Some(target) = tracker.sample(
            side,
            rect(info.rcMonitor),
            picture,
            nearside::geometry::Point {
                x: cursor.x,
                y: cursor.y,
            },
            std::time::Instant::now(),
        ) else {
            return Ok(());
        };
        // Never warp into a different window, even if it covers our client area.
        let hit = WindowFromPoint(POINT {
            x: target.x,
            y: target.y,
        });
        if GetAncestor(hit, GA_ROOT) == hwnd && still_active() {
            SetCursorPos(target.x, target.y)?;
        }
    }
    Ok(())
}
