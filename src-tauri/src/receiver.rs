use nearside::{geometry::Rect, runtime};
use std::{env, mem::size_of, os::windows::process::CommandExt, path::PathBuf, process::Command};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, HWND, RECT},
        System::{
            Diagnostics::ToolHelp::*,
            StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
            Threading::CREATE_NO_WINDOW,
        },
        UI::WindowsAndMessaging::*,
    },
    core::BOOL,
};

pub fn agent_window_ready(window: HWND) -> bool {
    // SAFETY: Windows validates the window handle.
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return false;
        }
        active_thread_desktop(GetWindowThreadProcessId(window, None))
    }
}

pub fn desktop_active() -> bool {
    // SAFETY: The calling thread belongs to the interactive Nearside process.
    active_thread_desktop(unsafe { windows::Win32::System::Threading::GetCurrentThreadId() })
}

fn active_thread_desktop(thread: u32) -> bool {
    // SAFETY: The desktop is borrowed. The output buffer is a live BOOL.
    unsafe {
        let Ok(desktop) = GetThreadDesktop(thread) else {
            return false;
        };
        let mut active = BOOL::default();
        GetUserObjectInformationW(
            HANDLE(desktop.0),
            UOI_IO,
            Some(std::ptr::from_mut(&mut active).cast()),
            size_of::<BOOL>() as u32,
            None,
        )
        .is_ok()
            && active.as_bool()
    }
}

fn receiver_pid() -> Result<Option<u32>, String> {
    let mut pid = None;
    // SAFETY: info is a live local with dwSize set. The snapshot is owned here and closed
    // exactly once, including when enumeration ends with an error.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.to_string())?;
        let mut info = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(handle, &mut info);
        let mut duplicate = false;
        while next.is_ok() {
            let name = String::from_utf16_lossy(&info.szExeFile);
            if name
                .trim_end_matches('\0')
                .eq_ignore_ascii_case("uxplay.exe")
                && pid.replace(info.th32ProcessID).is_some()
            {
                duplicate = true;
            }
            next = Process32NextW(handle, &mut info);
        }
        CloseHandle(handle).map_err(|e| e.to_string())?;
        if let Err(e) = next
            && e.code() != ERROR_NO_MORE_FILES.to_hresult()
        {
            return Err(e.to_string());
        }
        if duplicate {
            return Err("Keep only one UxPlay receiver running.".into());
        }
    }
    Ok(pid)
}

fn command(path: &std::path::Path) -> Result<Command, String> {
    if receiver_pid()?.is_some() {
        return Err("Close the running UxPlay receiver before connecting.".into());
    }
    let mut command = Command::new(path);
    command
        .current_dir(path.parent().ok_or("Missing build directory.")?)
        .args([
            "-n",
            "Nearside",
            "-nh",
            "-key",
            "-nofreeze",
            "-vs",
            "nearside",
            "-vsync",
            "no",
        ]);
    Ok(command)
}

pub fn start() -> Result<runtime::ReceiverProcess, String> {
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    let path = exe
        .parent()
        .ok_or("Missing application directory.")?
        .join("receiver")
        .join("bin")
        .join("uxplay.exe");
    let local = env::var_os("LOCALAPPDATA").ok_or("Cannot find local app data.")?;
    let data = PathBuf::from(local).join("Nearside").join("Receiver");
    let mut command = command(&path)?;
    command.creation_flags(CREATE_NO_WINDOW.0);
    runtime::configure(&mut command, &path, &data)?;
    crate::audio::route(&mut command)?;
    runtime::ReceiverProcess::start(&mut command)
}

fn client(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: r is a live, writable RECT. A closed window returns an error.
    unsafe { GetClientRect(hwnd, &mut r).ok()? };
    (r.right > 1 && r.bottom > 1).then_some(r)
}

pub struct Mirror {
    video: std::sync::Arc<nearside::video::Video>,
    destination: HWND,
    source_size: RECT,
    destination_size: RECT,
    pub preview: Rect,
}

impl Mirror {
    pub fn video(
        destination: HWND,
        video: std::sync::Arc<nearside::video::Video>,
        width: i32,
        height: i32,
    ) -> Result<Self, String> {
        if video.sender().is_none() || !(2..=8192).contains(&width) || !(2..=8192).contains(&height)
        {
            return Err("Invalid video stream.".into());
        }
        // The first frame replaces setup with the live toolbar, changing
        // the stage bounds. Wait for that layout before accepting input.
        Ok(Self {
            video,
            destination,
            source_size: RECT {
                right: width,
                bottom: height,
                ..Default::default()
            },
            destination_size: RECT::default(),
            preview: Rect::default(),
        })
    }

    pub fn layout(&mut self, area: Rect, viewport: Rect) {
        self.destination_size = client(self.destination).unwrap_or_default();
        let size = self.destination_size;
        self.preview = area
            .in_viewport(viewport, size.right, size.bottom)
            .map(|r| r.fit(self.source_size.right, self.source_size.bottom))
            .unwrap_or_default();
    }

    pub fn current(&self) -> bool {
        !self.video.ended()
    }

    pub fn layout_ready(&self) -> bool {
        self.preview.width >= 2
            && self.preview.height >= 2
            && client(self.destination) == Some(self.destination_size)
    }

    pub fn agent_ready(&self) -> bool {
        agent_window_ready(self.destination) && self.layout_ready() && self.current()
    }

    pub fn focused(&self) -> bool {
        // SAFETY: These take no pointers. IsIconic returns false for an invalid window.
        unsafe {
            GetForegroundWindow() == self.destination
                && !IsIconic(self.destination).as_bool()
                && self.layout_ready()
                && self.current()
        }
    }
}
