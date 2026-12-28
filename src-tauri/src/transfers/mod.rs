mod desktop;

use desktop::Desktop;
use nearside::transfer::{Offer, Server, View};
use serde::{Deserialize, Serialize};
use std::{
    net::Ipv4Addr,
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State, WebviewWindow};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

const CLOSED: &str = "Transfers closed. Open the panel again.";

#[derive(Default)]
struct Panel {
    generation: u64,
    server: Option<Server>,
    dropped: Option<PathBuf>,
    drop_error: bool,
}

#[derive(Default)]
pub struct Transfers(Mutex<Panel>);

impl Transfers {
    pub fn close(&self) {
        let closed = {
            let mut panel = self.0.lock().unwrap();
            let next = Panel {
                generation: panel.generation.wrapping_add(1),
                ..Default::default()
            };
            std::mem::replace(&mut *panel, next)
        };
        // Stopping the server can wait for a clipboard write. Do that without the lock.
        drop(closed);
    }

    pub fn drop_files(&self, paths: &[PathBuf]) {
        let mut panel = self.0.lock().unwrap();
        if panel.dropped.is_none()
            && let Some(server) = &panel.server
            && matches!(server.view(), View::Ready { .. })
        {
            // A drop only selects a file. Its contents stay private until Send is clicked.
            panel.drop_error = paths.len() != 1;
            panel.dropped = match paths {
                [file] => Some(file.clone()),
                _ => None,
            };
        }
    }
}

fn desktop(window: &WebviewWindow) -> Result<Desktop, &'static str> {
    let path = window.path();
    Ok(Desktop {
        downloads: path.download_dir().map_err(|_| "Cannot find Downloads.")?,
        pairing: path
            .local_data_dir()
            .map_err(|_| "Cannot find local storage.")?
            .join("Nearside/companion.dat"),
    })
}

#[derive(Serialize)]
pub struct Setup {
    addresses: Vec<Ipv4Addr>,
    paired: bool,
}

#[tauri::command]
pub async fn transfer_setup(window: WebviewWindow) -> Result<Setup, &'static str> {
    Ok(Setup {
        paired: desktop(&window)?.pairing.is_file(),
        addresses: transfer_addresses().await?,
    })
}

async fn transfer_addresses() -> Result<Vec<Ipv4Addr>, &'static str> {
    tauri::async_runtime::spawn_blocking(|| {
        // SAFETY: No pointers are passed. A thread that already uses another apartment
        // gets an error, which returns before the matching RoUninitialize.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map_err(|_| "Network information unavailable.")?;
        use windows::Networking::Connectivity::NetworkInformation;
        let primary = NetworkInformation::GetInternetConnectionProfile()
            .and_then(|profile| profile.NetworkAdapter())
            .and_then(|adapter| adapter.NetworkAdapterId())
            .ok();
        let ips = crate::diagnostics::ipv4_hosts()
            .map(|hosts| {
                hosts
                    .into_iter()
                    .map(|(ip, host)| {
                        let adapter = host
                            .IPInformation()
                            .and_then(|info| info.NetworkAdapter())
                            .and_then(|adapter| adapter.NetworkAdapterId())
                            .ok();
                        (ip, primary.is_some() && primary == adapter)
                    })
                    .collect()
            })
            .map_err(|_| "Cannot read network addresses.");
        // SAFETY: Balances the successful RoInitialize on this thread. `primary` and `ips`
        // hold plain values, so no WinRT object outlives the apartment.
        unsafe { RoUninitialize() };
        Ok(nearside::transfer::rank_addresses(ips?))
    })
    .await
    .map_err(|_| "Network check interrupted.")?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    view: View,
    verified: bool,
    dropped: Option<String>,
    drop_error: bool,
}

#[tauri::command]
pub fn transfer_status(transfers: State<'_, Transfers>) -> Option<Snapshot> {
    let panel = transfers.0.lock().unwrap();
    let server = panel.server.as_ref()?;
    let dropped = panel
        .dropped
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned());
    Some(Snapshot {
        view: server.view(),
        verified: server.verified(),
        dropped,
        drop_error: panel.drop_error,
    })
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Open { address: Ipv4Addr },
    Answer { id: u64, allow: bool },
    Clipboard,
    File,
    SendDrop,
    ClearDrop,
    Cancel,
    CancelFile { id: u64 },
    Forget,
    Close,
}

#[tauri::command]
pub async fn transfer_action(
    window: WebviewWindow,
    transfers: State<'_, Transfers>,
    action: Action,
) -> Result<(), &'static str> {
    if matches!(action, Action::Close) {
        transfers.close();
        return Ok(());
    }
    // SAFETY: Takes no arguments. The handle is only compared, never dereferenced.
    if unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }
        != window.hwnd().map_err(|_| CLOSED)?
        || window.is_minimized().unwrap_or(true)
    {
        return Err("Focus Nearside to continue.");
    }
    if matches!(action, Action::Forget) {
        transfers.close();
        return desktop(&window)?
            .forget()
            .map_err(|_| "Cannot remove the saved pairing.");
    }
    let generation = {
        let mut panel = transfers.0.lock().unwrap();
        if let Action::Open { .. } = action {
            if panel.server.is_some() {
                return Err("Transfers already open.");
            }
        } else {
            let server = panel.server.as_ref().ok_or(CLOSED)?;
            match action {
                Action::Answer { id, allow } => return server.answer(id, allow),
                Action::CancelFile { id } => return server.cancel_file(id),
                Action::Cancel => {
                    server.cancel_offer();
                    return Ok(());
                }
                Action::ClearDrop => {
                    panel.dropped = None;
                    panel.drop_error = false;
                    return Ok(());
                }
                _ if !matches!(server.view(), View::Ready { .. }) => {
                    return Err("Finish the current transfer first.");
                }
                _ => {}
            }
        }
        panel.generation
    };

    if let Action::Open { address } = action {
        if !transfer_addresses().await?.contains(&address) {
            return Err("Choose a private address on this PC.");
        }
        let storage = Arc::new(desktop(&window)?);
        let identity = storage
            .identity()
            .map_err(|_| "Cannot load pairing. Forget the phone to start again.")?;
        let server = Server::open(address, identity, storage)
            .await
            .map_err(|_| "Cannot start Transfers on this address. Check TCP port 48372.")?;
        let mut panel = transfers.0.lock().unwrap();
        if generation != panel.generation || panel.server.is_some() {
            return Err(CLOSED);
        }
        panel.server = Some(server);
        return Ok(());
    }

    // Do not hold a panel lock while the system picker or clipboard is open.
    let offer = match action {
        Action::Clipboard => tauri::async_runtime::spawn_blocking(desktop::clipboard_offer)
            .await
            .map_err(|_| "Clipboard read interrupted.")??,
        Action::File | Action::SendDrop => {
            let path = if matches!(action, Action::File) {
                let owner = window.hwnd().map_err(|_| CLOSED)?.0 as usize;
                tauri::async_runtime::spawn_blocking(move || {
                    desktop::choose_file(windows::Win32::Foundation::HWND(owner as _))
                })
                .await
                .map_err(|_| "File selection interrupted.")??
            } else {
                transfers.0.lock().unwrap().dropped.take()
            };
            let Some(path) = path else {
                return Ok(());
            };
            tauri::async_runtime::spawn_blocking(move || Offer::file(&path))
                .await
                .map_err(|_| "File read interrupted.")??
        }
        _ => return Err(CLOSED),
    };
    let panel = transfers.0.lock().unwrap();
    if generation != panel.generation {
        return Err(CLOSED);
    }
    panel.server.as_ref().ok_or(CLOSED)?.offer(offer)
}
