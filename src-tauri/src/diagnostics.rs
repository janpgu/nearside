use crate::bluetooth;
use windows::{
    Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

#[derive(serde::Serialize)]
pub struct Checks {
    network: Option<bool>,
    bluetooth: Option<String>,
}

fn has_network() -> windows::core::Result<bool> {
    let profiles = NetworkInformation::GetConnectionProfiles()?;
    for index in 0..profiles.Size()? {
        if profiles.GetAt(index)?.GetNetworkConnectivityLevel()? != NetworkConnectivityLevel::None {
            return Ok(true);
        }
    }
    Ok(false)
}

// Run independently of HID delivery. Do not start advertising, probe hosts or
// return profile names, addresses or pairing secrets to the WebView.
#[tauri::command]
pub async fn check_connection() -> Result<Checks, &'static str> {
    tauri::async_runtime::spawn_blocking(|| {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map_err(|_| "Windows device checks unavailable.")?;
        let checks = Checks {
            network: has_network().ok(),
            bluetooth: bluetooth::check_adapter().err().map(bluetooth::message),
        };
        unsafe { RoUninitialize() };
        Ok(checks)
    })
    .await
    .map_err(|_| "Device checks interrupted.")?
}
