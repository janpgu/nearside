use nearside::{
    geometry::Rect,
    sizing::{Frame, Sizing},
};
use std::{cell::Cell, mem::size_of};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_RAW_DPI},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[derive(Clone, serde::Serialize)]
pub struct Monitor {
    id: String,
    ppi: Option<u32>,
}

pub fn monitor(hwnd: HWND) -> Option<Monitor> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let handle = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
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
    let ppi = unsafe { GetDpiForMonitor(handle, MDT_RAW_DPI, &mut x, &mut y) }
        .ok()
        .filter(|_| (30..=600).contains(&x))
        .map(|_| x);
    Some(Monitor { id, ppi })
}

#[derive(Clone, Copy)]
struct Live {
    frame: Frame,
    previous_size: (i32, i32),
}

// Nearside has one top-level window. The subclass and all size changes run
// on its owning thread, with no locks held across synchronous window messages.
thread_local! {
    static LIVE: Cell<Option<Live>> = const { Cell::new(None) };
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
    unsafe {
        GetWindowRect(hwnd, &mut outer).ok()?;
        GetClientRect(hwnd, &mut client).ok()?;
        let handle = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(handle, &mut monitor).ok().ok()?;
    }
    let outer = rect(outer);
    let work = rect(monitor.rcWork);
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

unsafe extern "system" fn sizing_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match msg {
        WM_SIZING if l.0 != 0 => {
            if let Some(live) = LIVE.get()
                && let Some((current, sizing)) = bounds(hwnd, live.frame)
            {
                // WM_SIZING supplies a writable screen-space RECT for this call.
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
        WM_NCDESTROY => {
            LIVE.set(None);
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(sizing_proc), id) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}

pub fn install(hwnd: HWND) -> windows::core::Result<()> {
    unsafe { SetWindowSubclass(hwnd, Some(sizing_proc), 1, 0).ok() }
}

pub fn update(hwnd: HWND, frame: Option<Frame>, reset: bool) -> Result<(), String> {
    let previous = LIVE.get();
    let Some(source) = frame.or_else(|| previous.map(|s| s.frame)) else {
        return Ok(());
    };
    if unsafe { IsIconic(hwnd) }.as_bool() {
        if frame.is_none() {
            LIVE.set(None);
        }
        return Ok(());
    }
    if reset && unsafe { IsZoomed(hwnd) }.as_bool() {
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
    let (current, sizing) = bounds(hwnd, source).ok_or("Cannot measure the Nearside window.")?;
    let previous_size = previous.map_or((current.width, current.height), |s| s.previous_size);
    LIVE.set(frame.map(|frame| Live {
        frame,
        previous_size,
    }));
    if unsafe { IsZoomed(hwnd) }.as_bool() {
        return Ok(());
    }
    let target = if frame.is_some() {
        sizing.actual_size(current)
    } else {
        sizing.work.centered(current, previous_size)
    };
    if target != current {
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
