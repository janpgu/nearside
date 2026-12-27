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

// WinRT invokes this on a system thread. Defer device work to the receiver worker.
#[derive(Default)]
pub struct Network {
    changed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    subscription: Option<i64>,
    offline: bool,
}
impl Network {
    pub fn observe(&mut self) {
        use windows::Networking::Connectivity::NetworkStatusChangedEventHandler;
        let flag = self.changed.clone();
        self.subscription = NetworkInformation::NetworkStatusChanged(
            &NetworkStatusChangedEventHandler::new(move |_| {
                flag.store(true, std::sync::atomic::Ordering::Release);
                Ok(())
            }),
        )
        .ok();
    }
    pub fn offline(&mut self) -> bool {
        if self
            .changed
            .swap(false, std::sync::atomic::Ordering::Acquire)
            || self.offline
        {
            self.offline = matches!(has_network(), Ok(false));
        }
        self.offline
    }
}
impl Drop for Network {
    fn drop(&mut self) {
        if let Some(token) = self.subscription.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        }
    }
}
