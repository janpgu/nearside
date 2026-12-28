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
        // SAFETY: The pointer-free call affects this blocking thread only. Success, including
        // an already initialized apartment, is balanced below.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }
            .map_err(|_| "Windows device checks unavailable.")?;
        let checks = Checks {
            network: has_network().ok(),
            bluetooth: bluetooth::check_adapter().err().map(bluetooth::message),
        };
        // SAFETY: This balances the successful call above on the same thread. checks holds
        // only plain values, no WinRT objects.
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
    pub offline: bool,
    checked: Option<std::time::Instant>,
    addresses: nearside::recovery::Addresses,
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
    pub fn poll(&mut self, force: bool, live: bool) -> bool {
        if self
            .changed
            .swap(false, std::sync::atomic::Ordering::Acquire)
            || force
            || self.checked.is_none_or(|t| t.elapsed().as_secs() >= 5)
        {
            self.checked = Some(std::time::Instant::now());
            if let Ok(online) = has_network() {
                self.offline = !online;
            }
            if force {
                self.addresses.reset(addresses().ok());
            } else if let Ok(next) = addresses() {
                return self.addresses.replaced(next, live);
            }
        }
        false
    }
}
pub fn addresses() -> windows::core::Result<Vec<std::net::Ipv4Addr>> {
    Ok(ipv4_hosts()?.into_iter().map(|(ip, _)| ip).collect())
}

pub fn ipv4_hosts()
-> windows::core::Result<Vec<(std::net::Ipv4Addr, windows::Networking::HostName)>> {
    use windows::Networking::HostNameType;
    let hosts = NetworkInformation::GetHostNames()?;
    let mut result = Vec::new();
    for index in 0..hosts.Size()? {
        let host = hosts.GetAt(index)?;
        if host.Type()? == HostNameType::Ipv4
            && let Ok(ip) = host
                .CanonicalName()?
                .to_string_lossy()
                .parse::<std::net::Ipv4Addr>()
            && !ip.is_loopback()
            && !ip.is_link_local()
        {
            result.push((ip, host));
        }
    }
    Ok(result)
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(token) = self.subscription.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(token);
        }
    }
}
