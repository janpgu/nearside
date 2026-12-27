use nearside::{geometry::Rect, runtime};
use std::{
    env,
    ffi::OsString,
    mem::size_of,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::PathBuf,
    process::Command,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, HWND, LPARAM, RECT},
        Graphics::Dwm::*,
        System::{
            Diagnostics::ToolHelp::*,
            StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
            Threading::{CREATE_NEW_CONSOLE, CREATE_NO_WINDOW},
        },
        UI::{Controls::Dialogs::*, WindowsAndMessaging::*},
    },
    core::{BOOL, PWSTR, w},
};

pub fn agent_window_ready(window: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return false;
        }
        // The foreground app can change. Block input on a locked or secure desktop.
        let Ok(desktop) = GetThreadDesktop(GetWindowThreadProcessId(window, None)) else {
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
    // The snapshot is owned here, including when enumeration ends with an error.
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

// Standalone developer builds can still launch a manually selected UxPlay.
fn select_receiver(owner: HWND) -> Result<Option<PathBuf>, String> {
    let mut file = [0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: w!("Select your trusted uxplay.exe to start AirPlay"),
        lpstrFilter: w!("UxPlay\0uxplay.exe\0\0"),
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    unsafe {
        if !GetOpenFileNameW(&mut dialog).as_bool() {
            return match CommDlgExtendedError().0 {
                0 => Ok(None),
                code => Err(format!("Cannot open the file picker ({code}).")),
            };
        }
    }
    let len = file.iter().position(|&n| n == 0).unwrap_or(file.len());
    let path = PathBuf::from(OsString::from_wide(&file[..len]));
    if !path
        .file_name()
        .is_some_and(|s| s.eq_ignore_ascii_case("uxplay.exe"))
    {
        return Err("Choose uxplay.exe from your UxPlay build folder.".into());
    }
    Ok(Some(path))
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
            if cfg!(feature = "bundled-receiver") {
                "nearside"
            } else {
                "d3d11videosink"
            },
            "-vsync",
            "no",
        ]);
    Ok(command)
}

pub fn start_bundled() -> Result<runtime::ReceiverProcess, String> {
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

pub fn launch_external(owner: HWND) -> Result<(), String> {
    let Some(path) = select_receiver(owner)? else {
        return Ok(());
    };
    let mut command = command(&path)?;
    command.creation_flags(CREATE_NEW_CONSOLE.0).arg("-pin");
    if let Some(root) = path
        .ancestors()
        .find(|p| p.join("ucrt64/bin/gst-inspect-1.0.exe").is_file())
    {
        let bin = root.join("ucrt64/bin");
        let current = env::var_os("PATH").unwrap_or_default();
        let dirs = std::iter::once(bin).chain(env::split_paths(&current));
        command.env("PATH", env::join_paths(dirs).map_err(|e| e.to_string())?);
        if let Some(home) = path
            .ancestors()
            .find(|p| p.parent() == Some(root.join("home").as_path()))
        {
            command.env("HOME", home);
        }
    }
    // UxPlay owns the console, PIN, and lifetime. Closing Nearside leaves it running.
    let mut child = command
        .spawn()
        .map_err(|e| format!("Cannot start UxPlay: {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

struct Search {
    pid: u32,
    windows: Vec<HWND>,
}

unsafe extern "system" fn collect_window(hwnd: HWND, param: LPARAM) -> BOOL {
    // EnumWindows calls synchronously with a pointer to the caller's Search.
    unsafe {
        let search = &mut *(param.0 as *mut Search);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == search.pid && IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            let mut class = [0; 64];
            let length = GetClassNameW(hwnd, &mut class);
            if length > 0
                && String::from_utf16_lossy(&class[..length as usize]) != "ConsoleWindowClass"
            {
                search.windows.push(hwnd);
            }
        }
    }
    true.into()
}

fn client(hwnd: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd, &mut r).ok()? };
    (r.right > 1 && r.bottom > 1).then_some(r)
}

enum Source {
    Video(std::sync::Arc<nearside::video::Video>),
    External {
        window: HWND,
        pid: u32,
        thumbnail: isize,
    },
}

pub struct Mirror {
    source: Source,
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
            source: Source::Video(video),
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

    pub fn attach(destination: HWND, area: Rect) -> Result<Self, String> {
        let pid = receiver_pid()?.ok_or("Start UxPlay first.")?;
        let mut search = Search {
            pid,
            windows: Vec::new(),
        };
        unsafe {
            EnumWindows(
                Some(collect_window),
                LPARAM(&mut search as *mut Search as isize),
            )
        }
        .map_err(|e| e.to_string())?;
        let &[source] = search.windows.as_slice() else {
            return Err("Start Screen Mirroring and keep one UxPlay video window restored.".into());
        };
        let source_size = client(source).ok_or("Restore the UxPlay video window.")?;
        let destination_size = client(destination).ok_or("Restore Nearside.")?;
        let thumbnail =
            unsafe { DwmRegisterThumbnail(destination, source) }.map_err(|e| e.to_string())?;
        let mut mirror = Self {
            source: Source::External {
                window: source,
                pid,
                thumbnail,
            },
            destination,
            source_size,
            destination_size,
            preview: Rect::default(),
        };
        mirror.layout_thumbnail(area)?;
        Ok(mirror)
    }

    pub fn layout(&mut self, area: Rect, viewport: Rect) -> Result<(), String> {
        if let Source::External { .. } = self.source {
            return self.layout_thumbnail(area);
        }
        self.destination_size = client(self.destination).unwrap_or_default();
        let size = self.destination_size;
        self.preview = area
            .in_viewport(viewport, size.right, size.bottom)
            .map(|r| r.fit(self.source_size.right, self.source_size.bottom))
            .unwrap_or_default();
        Ok(())
    }

    fn layout_thumbnail(&mut self, area: Rect) -> Result<(), String> {
        self.destination_size = client(self.destination).ok_or("Restore Nearside.")?;
        if !area.valid_in(self.destination_size.right, self.destination_size.bottom) {
            return Err("Preview size changed. Restore Nearside and reconnect.".into());
        }
        self.preview = area.fit(self.source_size.right, self.source_size.bottom);
        let Source::External { thumbnail, .. } = self.source else {
            return Ok(());
        };
        let p = self.preview;
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: RECT {
                left: p.x,
                top: p.y,
                right: p.x + p.width,
                bottom: p.y + p.height,
            },
            fVisible: true.into(),
            fSourceClientAreaOnly: true.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(thumbnail, &props) }.map_err(|e| e.to_string())
    }

    pub fn current(&self) -> bool {
        match &self.source {
            Source::Video(video) => !video.ended(),
            Source::External { window, pid, .. } => unsafe {
                let mut owner = 0;
                IsWindowVisible(*window).as_bool()
                    && !IsIconic(*window).as_bool()
                    && GetWindowThreadProcessId(*window, Some(&mut owner)) != 0
                    && owner == *pid
                    && client(*window) == Some(self.source_size)
            },
        }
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
        unsafe {
            GetForegroundWindow() == self.destination
                && !IsIconic(self.destination).as_bool()
                && self.layout_ready()
                && self.current()
        }
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        if let Source::External { thumbnail, .. } = self.source {
            unsafe {
                let _ = DwmUnregisterThumbnail(thumbnail);
            }
        }
    }
}
