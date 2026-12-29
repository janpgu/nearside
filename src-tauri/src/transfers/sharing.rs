use super::{Desktop, Server, View};
use std::{net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::sync::Mutex;
use windows::Win32::{
    Networking::NetworkListManager::{
        INetworkListManager, NLM_NETWORK_CATEGORY_PRIVATE, NetworkListManager,
    },
    System::{
        Com::{CLSCTX_ALL, CoCreateInstance},
        WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    },
};

// An RFC 1918 address alone does not distinguish home Wi-Fi from a public hotspot.
fn private_profile(ip: Ipv4Addr) -> windows::core::Result<bool> {
    let Some((_, host)) = crate::diagnostics::ipv4_hosts()?
        .into_iter()
        .find(|(addr, _)| *addr == ip)
    else {
        return Ok(false);
    };
    let adapter = host.IPInformation()?.NetworkAdapter()?.NetworkAdapterId()?;
    // SAFETY: COM is initialized on this thread. Next receives a single writable
    // slot and a live count. No interface leaves this apartment.
    unsafe {
        let manager: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL)?;
        let connections = manager.GetNetworkConnections()?;
        loop {
            let mut slot = [None];
            let mut count = 0;
            connections.Next(&mut slot, Some(&mut count))?;
            let [Some(connection)] = slot else {
                return Ok(false);
            };
            if connection.GetAdapterId()? == adapter {
                return Ok(connection.GetNetwork()?.GetCategory()? == NLM_NETWORK_CATEGORY_PRIVATE);
            }
        }
    }
}

pub(super) fn allowed(ip: Ipv4Addr) -> bool {
    // SAFETY: Balance successful initialization on this same blocking thread.
    unsafe {
        if !ip.is_private() || RoInitialize(RO_INIT_MULTITHREADED).is_err() {
            return false;
        }
        let private = private_profile(ip).unwrap_or(false);
        RoUninitialize();
        private && crate::receiver::desktop_active()
    }
}

#[derive(Default)]
pub(super) struct Sharing {
    pub address: Option<Ipv4Addr>,
    pub server: Option<Server>,
}

impl Sharing {
    pub fn restore(storage: Arc<Desktop>) -> Arc<Mutex<Self>> {
        let address = if storage.pairing.is_file() {
            storage.identity().ok().and_then(|id| id.shared_address)
        } else {
            None
        };
        let state = Arc::new(Mutex::new(Self {
            address,
            server: None,
        }));
        let weak = Arc::downgrade(&state);
        tauri::async_runtime::spawn(async move {
            while let Some(state) = weak.upgrade() {
                state.lock().await.refresh(&storage).await;
                drop(state);
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        });
        state
    }

    async fn refresh(&mut self, storage: &Arc<Desktop>) {
        let Some(ip) = self.address else { return };
        if !available(ip).await {
            self.server = None;
            return;
        }
        if self
            .server
            .as_ref()
            .is_some_and(|s| !matches!(s.view(), View::Stopped { .. } | View::Expired))
        {
            return;
        }
        self.server = match storage.identity() {
            Ok(id) if id.shared_address == Some(ip) => {
                Server::shared(id, storage.clone()).await.ok()
            }
            _ => None,
        };
    }

    pub async fn set(
        &mut self,
        storage: Arc<Desktop>,
        address: Option<Ipv4Addr>,
    ) -> Result<(), &'static str> {
        let mut identity = storage.identity().map_err(|_| "Cannot load pairing.")?;
        if !identity.paired() {
            return Err("Pair your device first.");
        }
        if address == self.address && self.server.is_some() {
            return Ok(());
        }
        identity.shared_address = address;
        let server = if let Some(ip) = address {
            if !available(ip).await {
                return Err("Unlock Windows and choose an address on a Private network.");
            }
            Some(
                Server::shared(identity.clone(), storage.clone())
                    .await
                    .map_err(|_| "Cannot start Shared clipboard. Check TCP port 48373.")?,
            )
        } else {
            None
        };
        storage
            .update(&identity)
            .map_err(|_| "Couldn’t save the clipboard setting.")?;
        *self = Self { address, server };
        Ok(())
    }
}

async fn available(ip: Ipv4Addr) -> bool {
    tokio::task::spawn_blocking(move || allowed(ip))
        .await
        .unwrap_or(false)
}
