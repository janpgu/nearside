use crate::controller::{ClipboardAccess, Controller};
use arboard::{Clipboard, ImageData, SetExtWindows};
use if_addrs::{IfAddr, Ifv4Addr};
use nearside::clipboard::{
    Candidate, Item, local_peer,
    wire::{self, Reply, Transfer},
};
use nearside::input::ShortcutTrigger;
use russh::keys::{Algorithm, PrivateKey};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    net::Ipv4Addr,
    path::PathBuf,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use tokio::{
    net::TcpListener,
    time::{sleep, timeout},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

const STORE: &str = "Cannot read or save clipboard pairing in this Windows account.";
const CANCELED: &str = "Clipboard canceled. Keep the mirror active and focused.";
const NETWORK: &str = "Choose a private PC network shared with the iPhone.";
const UNPAIRED: &str = "Pair Shortcuts with this iPhone first.";
const BUSY: &str = "Finish the current clipboard request first.";
const PORT: u16 = 48371;
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Serialize, Deserialize, Clone)]
struct Pairing {
    target: [u8; 32],
    phone: String,
    address: Ipv4Addr,
    automatic: bool,
    #[serde(default)]
    trigger: ShortcutTrigger,
}

#[derive(Default)]
pub struct State {
    // At most one connection, bound only while a user request is pending.
    candidate: tokio::sync::Mutex<Option<Candidate>>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Action {
    Inspect,
    Pair {
        address: Ipv4Addr,
    },
    Confirm {
        phone: String,
    },
    Forget,
    Assign {
        trigger: ShortcutTrigger,
        receive: bool,
    },
    Automate {
        trigger: Option<ShortcutTrigger>,
    },
    Send,
    Receive,
}

#[derive(Serialize)]
pub struct Info {
    addresses: Vec<Ipv4Addr>,
    host: String,
    paired: Option<Ipv4Addr>,
    candidate: Option<String>,
    trigger: Option<ShortcutTrigger>,
}

fn path(name: &str) -> Result<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(STORE)?).join("Nearside");
    fs::create_dir_all(&dir).map_err(|_| STORE)?;
    Ok(dir.join(name))
}

// DPAPI protects the private host key and binding for the current Windows user.
fn protect(input: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let source = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| STORE)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // Both calls allocate the output with LocalAlloc. The input is read-only.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &source,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &source,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 || out.pbData.is_null() {
            return Err(STORE);
        }
        let data = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData.cast());
        Ok(data)
    }
}

fn host_key() -> Result<PrivateKey> {
    let file = path("clipboard-host.bin")?;
    match fs::read(&file) {
        Ok(blob) => PrivateKey::from_bytes(&protect(&blob, false)?).map_err(|_| STORE),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let key =
                PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).map_err(|_| STORE)?;
            fs::write(file, protect(&key.to_bytes().map_err(|_| STORE)?, true)?)
                .map_err(|_| STORE)?;
            Ok(key)
        }
        Err(_) => Err(STORE),
    }
}

impl Pairing {
    fn load(target: [u8; 32]) -> Result<Option<Self>> {
        let blob = match fs::read(path("clipboard-phone.bin")?) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err(STORE),
        };
        let saved: Self = serde_json::from_slice(&protect(&blob, false)?).map_err(|_| STORE)?;
        Ok((target == saved.target).then_some(saved))
    }
    fn save(&self) -> Result<()> {
        fs::write(
            path("clipboard-phone.bin")?,
            protect(&serde_json::to_vec(self).map_err(|_| STORE)?, true)?,
        )
        .map_err(|_| STORE)
    }
}

pub fn forget() -> Result<()> {
    match fs::remove_file(path("clipboard-phone.bin")?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(STORE),
    }
}

fn networks() -> Result<Vec<Ifv4Addr>> {
    Ok(if_addrs::get_if_addrs()
        .map_err(|_| NETWORK)?
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_p2p())
        .filter_map(|i| match i.addr {
            IfAddr::V4(a) if a.ip.is_private() && !a.netmask.is_unspecified() => Some(a),
            _ => None,
        })
        .collect())
}

fn read_clipboard() -> Result<String> {
    let mut clip = Clipboard::new().map_err(|_| "Windows clipboard is busy.")?;
    let item = if let Ok(text) = clip.get_text() {
        Item::Text(text)
    } else {
        let image = clip
            .get_image()
            .map_err(|_| "Copy text or an image on Windows first.")?;
        Item::Image(
            image::RgbaImage::from_raw(
                image.width.try_into().map_err(|_| "Image too wide.")?,
                image.height.try_into().map_err(|_| "Image too tall.")?,
                image.bytes.into_owned(),
            )
            .ok_or("Cannot read this image.")?,
        )
    };
    drop(clip);
    item.encode()
}

fn write_clipboard(item: Item, access: &ClipboardAccess) -> Result<()> {
    let err = "Windows clipboard is busy. Try again.";
    let mut clipboard = Clipboard::new().map_err(|_| err)?;
    let writer = clipboard
        .set()
        .exclude_from_cloud()
        .exclude_from_history()
        .exclude_from_monitoring();
    if !access.current() {
        return Err(CANCELED);
    }
    match item {
        Item::Text(text) => writer.text(text),
        Item::Image(image) => writer.image(ImageData {
            width: image.width() as usize,
            height: image.height() as usize,
            bytes: image.into_raw().into(),
        }),
    }
    .map_err(|_| err)
}

async fn transfer(
    controller: &Controller,
    access: &ClipboardAccess,
    token: u64,
    network: &Ifv4Addr,
    key: PrivateKey,
    request: Transfer,
    trigger: Option<ShortcutTrigger>,
) -> Result<Reply> {
    let listener = TcpListener::bind((network.ip, PORT))
        .await
        .map_err(|_| "Cannot open the selected address on port 48371.")?;
    if !access.current() {
        return Err(CANCELED);
    }
    if let Some(trigger) = trigger {
        let receive = matches!(request, Transfer::Receive { .. });
        controller.trigger_shortcut(token, trigger, receive).await?;
    }
    let (stream, peer) = listener.accept().await.map_err(|_| NETWORK)?;
    drop(listener);
    let std::net::IpAddr::V4(peer) = peer.ip() else {
        return Err(NETWORK);
    };
    if !local_peer(network.ip, network.netmask, peer) {
        return Err(NETWORK);
    }
    wire::serve(stream, key, request).await
}

async fn canceled(access: &ClipboardAccess) {
    while access.current() {
        sleep(Duration::from_millis(50)).await;
    }
}

#[tauri::command]
pub async fn clipboard(
    controller: tauri::State<'_, Controller>,
    state: tauri::State<'_, State>,
    token: u64,
    action: Action,
) -> std::result::Result<Info, &'static str> {
    let mut candidate = state.candidate.try_lock().map_err(|_| BUSY)?;
    let access = controller.clipboard_access(token)?;
    let target = access.target;
    let changes = matches!(
        action,
        Action::Confirm { .. } | Action::Forget | Action::Automate { .. }
    );
    let key = host_key()?;
    let interfaces = networks()?;
    let mut info = Info {
        addresses: interfaces.iter().map(|n| n.ip).collect(),
        host: wire::fingerprint(key.public_key()),
        paired: None,
        candidate: None,
        trigger: None,
    };
    let mut saved = if matches!(action, Action::Forget) {
        None
    } else {
        Pairing::load(target)?
    };
    if !access.current() {
        return Err(CANCELED);
    }
    match action {
        Action::Inspect => {
            candidate.take();
        }
        Action::Forget => {
            forget()?;
            candidate.take();
        }
        Action::Confirm { phone } => {
            let pending = candidate.take().ok_or(UNPAIRED)?;
            if !pending.matches(target, token, &phone, Instant::now()) {
                return Err("Pairing expired. Start again.");
            }
            Pairing {
                target,
                address: pending.address,
                phone,
                automatic: false,
                trigger: ShortcutTrigger::Buttons,
            }
            .save()?;
        }
        Action::Assign { trigger, receive } => {
            saved.as_ref().ok_or(UNPAIRED)?;
            controller.trigger_shortcut(token, trigger, receive).await?;
        }
        Action::Automate { trigger } => {
            let pair = saved.as_mut().ok_or(UNPAIRED)?;
            pair.automatic = trigger.is_some();
            if let Some(trigger) = trigger {
                pair.trigger = trigger;
            }
            pair.save()?;
        }
        Action::Pair { .. } | Action::Receive | Action::Send => {
            let (address, request, trigger) = match action {
                Action::Pair { address } => {
                    candidate.take();
                    (address, Transfer::Pair, None)
                }
                _ => {
                    let pair = saved.as_ref().ok_or(UNPAIRED)?;
                    let phone = pair.phone.clone();
                    let transfer = if matches!(action, Action::Send) {
                        let check = access.clone();
                        let data = tokio::task::spawn_blocking(move || {
                            if !check.current() {
                                return Err(CANCELED);
                            }
                            read_clipboard()
                        })
                        .await
                        .map_err(|_| "Cannot read the Windows clipboard.")??;
                        Transfer::Send { phone, data }
                    } else {
                        Transfer::Receive { phone }
                    };
                    (
                        pair.address,
                        transfer,
                        pair.automatic.then_some(pair.trigger),
                    )
                }
            };
            let network = interfaces.iter().find(|n| n.ip == address).ok_or(NETWORK)?;
            let seconds = if matches!(request, Transfer::Pair) {
                90
            } else {
                45
            };
            let work = transfer(&controller, &access, token, network, key, request, trigger);
            let result = tokio::select! {
                biased;
                _ = canceled(&access) => return Err(CANCELED),
                result = timeout(Duration::from_secs(seconds), work) => result
                    .map_err(|_| "Timed out. Check the Shortcut, private network and Windows firewall.")??,
            };
            if !access.current() {
                return Err(CANCELED);
            }
            match result {
                Reply::Candidate(phone) => {
                    info.candidate = Some(phone.clone());
                    candidate.replace(Candidate {
                        target,
                        token,
                        address,
                        phone,
                        seen: Instant::now(),
                    });
                }
                Reply::Received(data) => {
                    tokio::task::spawn_blocking(move || {
                        write_clipboard(Item::decode(data)?, &access)
                    })
                    .await
                    .map_err(|_| "Cannot update the Windows clipboard.")??;
                }
                Reply::Sent => {}
            }
        }
    }
    if changes {
        saved = Pairing::load(target)?;
    }
    if let Some(pair) = saved {
        info.paired = Some(pair.address);
        info.trigger = pair.automatic.then_some(pair.trigger);
    }
    Ok(info)
}
