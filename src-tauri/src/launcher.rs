// Recognition is a local preference. It never authenticates or authorizes a client.
use nearside::agent_session::Launcher;
use sha2::{Digest, Sha256};
use std::{ffi::OsString, fs::File, io::Read, os::windows::ffi::OsStringExt, path::PathBuf};
use windows::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE},
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

fn creation(handle: HANDLE) -> Option<u64> {
    let mut time = FILETIME::default();
    // SAFETY: All four pointers refer to live, writable FILETIME values. Windows validates
    // the handle and its access rights.
    unsafe {
        GetProcessTimes(
            handle,
            &mut time,
            &mut FILETIME::default(),
            &mut FILETIME::default(),
            &mut FILETIME::default(),
        )
        .ok()?;
    }
    Some((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime))
}

pub fn identify(pid: u32) -> Option<Launcher> {
    // SAFETY: entry is a live local with dwSize set. Every handle comes from a successful
    // call here, is used only while open and is closed exactly once.
    let path = unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut result = Process32FirstW(snapshot, &mut entry);
        while result.is_ok() && entry.th32ProcessID != pid {
            result = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot).ok()?;
        result.ok()?;
        let child = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let started = creation(child);
        CloseHandle(child).ok()?;
        let parent = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            entry.th32ParentProcessID,
        )
        .ok()?;
        let born = creation(parent);
        let path = crate::pipe::image(parent);
        CloseHandle(parent).ok()?;
        if born? > started? {
            return None;
        }
        PathBuf::from(OsString::from_wide(&path.ok()?))
    };
    if !path.is_absolute() || path.to_string_lossy().starts_with(r"\\") {
        return None;
    }
    let mut file = File::open(&path).ok()?;
    if file.metadata().ok()?.len() > 512 * 1024 * 1024 {
        return None;
    }
    let mut hash = Sha256::new().chain_update(path.as_os_str().as_encoded_bytes());
    let mut buf = [0; 65536];
    loop {
        let len = file.read(&mut buf).ok()?;
        if len == 0 {
            break;
        }
        hash.update(&buf[..len]);
    }
    Some(Launcher {
        name: path.file_name()?.to_str()?.into(),
        digest: {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD.encode(hash.finalize())
        },
    })
}
