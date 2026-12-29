//! Manual transfers and opt-in clipboard requests from one paired phone.
//! The transfer protocol has no access to the mirror or input controller.
mod wire;

use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use qrcode::{QrCode, render::svg};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io,
    net::{Ipv4Addr, SocketAddrV4},
    ops::RangeInclusive,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, pki_types::PrivatePkcs8KeyDer, version::TLS13},
};

pub const PORT: u16 = 48372;
const CLIPBOARD_PORT: u16 = 48373;

enum Access {
    Manual(String),
    Clipboard(Ipv4Addr),
}

// Windows may also list virtual adapters. Prefer the active connection without
// assuming that a specific private range belongs to the physical network.
pub fn rank_addresses(mut adapters: Vec<(Ipv4Addr, bool)>) -> Vec<Ipv4Addr> {
    adapters.sort_unstable_by_key(|&(ip, primary)| (!primary, ip));
    let mut addresses = Vec::new();
    for (ip, _) in adapters {
        if ip.is_private() && !addresses.contains(&ip) {
            addresses.push(ip);
        }
    }
    addresses
}

const TTL: Duration = Duration::from_secs(90);

#[derive(Clone, Serialize, Deserialize)]
pub struct Identity {
    cert: Vec<u8>,
    key: Vec<u8>,
    peer: Option<[u8; 32]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shared_address: Option<Ipv4Addr>,
}

impl Identity {
    pub fn new() -> io::Result<Self> {
        let generated = rcgen::generate_simple_self_signed(vec!["nearside.local".into()])
            .map_err(io::Error::other)?;
        Ok(Self {
            cert: generated.cert.der().to_vec(),
            key: generated.signing_key.serialize_der(),
            peer: None,
            shared_address: None,
        })
    }

    pub fn paired(&self) -> bool {
        self.peer.is_some()
    }

    fn tls(&self) -> io::Result<TlsAcceptor> {
        let config = ServerConfig::builder_with_provider(
            tokio_rustls::rustls::crypto::aws_lc_rs::default_provider().into(),
        )
        .with_protocol_versions(&[&TLS13])
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(
            vec![self.cert.clone().into()],
            PrivatePkcs8KeyDer::from(self.key.clone()).into(),
        )
        .map_err(io::Error::other)?;
        Ok(TlsAcceptor::from(Arc::new(config)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Png,
    File,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub kind: Kind,
    pub size: u64,
    pub name: Option<String>,
}

impl Item {
    pub fn validate(&self) -> Result<(), &'static str> {
        let limit = match self.kind {
            Kind::Text => 1,
            Kind::Png => 16,
            Kind::File => 256,
        };
        if self.size == 0 || self.size > limit * 1024 * 1024 {
            return Err(
                "Choose a nonempty item up to 1 MiB of text, 16 MiB of PNG or 256 MiB per file.",
            );
        }
        match (&self.kind, self.name.as_deref()) {
            (Kind::Text | Kind::Png, None) => Ok(()),
            (Kind::File, Some(name)) if safe_name(name) => Ok(()),
            _ => Err("Rename this file and try again."),
        }
    }
}

/// Characters a filename may not contain. The companion's `Item.forbidden` must list the same
/// ranges. Both are checked against `names.json`.
const FORBIDDEN: &[RangeInclusive<char>] = &[
    // Controls and characters Windows reserves for paths, streams and patterns
    '\0'..='\u{1f}',
    '"'..='"',
    '*'..='*',
    '/'..='/',
    ':'..=':',
    '<'..='<',
    '>'..='?',
    '\\'..='\\',
    '|'..='|',
    '\u{7f}'..='\u{9f}',
    // Invisible, blank or direction-changing characters that can disguise a name.
    // ZWNJ, ZWJ and variation selectors stay allowed for emoji and written languages.
    '\u{ad}'..='\u{ad}',
    '\u{34f}'..='\u{34f}',
    '\u{61c}'..='\u{61c}',
    '\u{115f}'..='\u{1160}',
    '\u{17b4}'..='\u{17b5}',
    '\u{180e}'..='\u{180e}',
    '\u{200b}'..='\u{200b}',
    '\u{200e}'..='\u{200f}',
    '\u{2028}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{3164}'..='\u{3164}',
    '\u{feff}'..='\u{feff}',
    '\u{ffa0}'..='\u{ffa0}',
    '\u{fff9}'..='\u{fffb}',
    '\u{1bca0}'..='\u{1bca3}',
    '\u{1d173}'..='\u{1d17a}',
    '\u{e0000}'..='\u{e007f}',
];

fn safe_name(name: &str) -> bool {
    // A joiner has nothing to join at either end, where it could hide a dot or an extension.
    let edge = ['.', ' ', '\u{200c}', '\u{200d}'];
    !name.is_empty()
        && name.len() <= 180
        && !name.starts_with(edge)
        && !name.ends_with(edge)
        && !name
            .chars()
            .any(|c| FORBIDDEN.iter().any(|range| range.contains(&c)))
}

enum Contents {
    Clipboard(Vec<u8>),
    File(File),
}
pub struct Offer {
    id: u64,
    item: Item,
    contents: Contents,
    expires: Instant,
}

impl Offer {
    pub fn file(path: &Path) -> Result<Self, &'static str> {
        use std::io::{Read, Seek};

        const READ_ERROR: &str = "Cannot read the selected file.";
        const COPY_ERROR: &str = "Cannot prepare a temporary copy. Check available disk space.";
        let file = File::open(path).map_err(|_| "Cannot open the selected file.")?;
        let meta = file.metadata().map_err(|_| READ_ERROR)?;
        if !meta.is_file() {
            return Err("Choose one file, not a folder.");
        }
        let item = Item {
            kind: Kind::File,
            size: meta.len(),
            name: path.file_name().and_then(|n| n.to_str()).map(str::to_owned),
        };
        item.validate()?;

        // Bound the copy even if a writer keeps appending. Only the snapshot
        // stays open while the phone decides whether to collect the offer.
        let mut snapshot = tempfile::tempfile().map_err(|_| COPY_ERROR)?;
        let copied =
            io::copy(&mut (&file).take(item.size), &mut snapshot).map_err(|_| COPY_ERROR)?;
        let after = file.metadata().map_err(|_| READ_ERROR)?;
        if copied != item.size
            || after.len() != item.size
            || after.modified().map_err(|_| READ_ERROR)?
                != meta.modified().map_err(|_| READ_ERROR)?
        {
            return Err("The file changed while preparing it. Select it again.");
        }
        snapshot.rewind().map_err(|_| COPY_ERROR)?;
        Ok(Self {
            item,
            id: getrandom::u64().map_err(|_| "Cannot prepare this item.")?,
            contents: Contents::File(snapshot),
            expires: Instant::now() + TTL,
        })
    }

    pub fn clipboard(kind: Kind, bytes: Vec<u8>) -> Result<Self, &'static str> {
        let item = Item {
            kind,
            size: bytes.len() as u64,
            name: None,
        };
        item.validate()?;
        Ok(Self {
            item,
            id: getrandom::u64().map_err(|_| "Cannot prepare this item.")?,
            contents: Contents::Clipboard(bytes),
            expires: Instant::now() + TTL,
        })
    }
}

/// Writes prepared data to the clipboard.
pub type Publish = Box<dyn FnOnce() -> io::Result<()> + Send>;

// Implementations keep storage and clipboard access local to the desktop.
pub trait Destination: Send + Sync + 'static {
    fn unlocked(&self) -> bool;
    fn sharing_allowed(&self, address: Ipv4Addr) -> bool;
    fn read_clipboard(&self, kind: Kind) -> Result<Offer, &'static str>;
    fn remember(&self, identity: &Identity) -> io::Result<()>;
    /// Decodes and checks the data without touching the clipboard. The returned step
    /// runs only while the listener is still authorized.
    fn clipboard(&self, kind: Kind, bytes: Vec<u8>) -> io::Result<Publish>;
    fn folder(&self) -> io::Result<PathBuf>;
    /// Marks a complete file as downloaded before it gets its final name. Returns
    /// false when the drive cannot store the mark.
    fn mark(&self, file: &Path) -> io::Result<bool>;
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum View {
    Pair {
        qr: String,
        seconds: u64,
    },
    Confirm {
        id: u64,
        code: String,
    },
    Incoming {
        id: u64,
        item: Item,
    },
    Offering {
        item: Item,
        connected: bool,
        seconds: u64,
    },
    Progress {
        id: u64,
        sent: u64,
        total: u64,
        receiving: bool,
    },
    Busy,
    Ready {
        connected: bool,
        message: Option<String>,
    },
    Expired,
    Stopped {
        reason: &'static str,
    },
}

struct Prompt {
    id: u64,
    code: Option<String>,
    item: Option<Item>,
    answer: oneshot::Sender<bool>,
}

struct FileProgress {
    id: u64,
    sent: u64,
    total: u64,
    receiving: bool,
    cancel: oneshot::Sender<()>,
}

#[derive(Default)]
struct Panel {
    paired: bool,
    verified: bool,
    updates: tokio::sync::watch::Sender<()>,
    prompt: Option<Prompt>,
    offer: Option<Offer>,
    busy: bool,
    progress: Option<FileProgress>,
    message: Option<String>,
    stopped: Option<&'static str>,
    closed: bool,
}

impl Panel {
    fn expire(&mut self) {
        if self
            .offer
            .as_ref()
            .is_some_and(|o| Instant::now() >= o.expires)
        {
            self.offer = None;
            self.updates.send_replace(());
            self.message = Some("Offer expired. Send it again when ready.".into());
        }
    }
}

pub struct Server {
    panel: Arc<Mutex<Panel>>,
    publishing: Arc<Mutex<()>>,
    worker: JoinHandle<()>,
    qr: String,
    expires: Instant,
}

fn remaining(deadline: Instant) -> u64 {
    deadline
        .saturating_duration_since(Instant::now())
        .as_secs_f64()
        .ceil() as u64
}

impl Server {
    pub async fn open(
        ip: Ipv4Addr,
        identity: Identity,
        destination: Arc<dyn Destination>,
    ) -> io::Result<Self> {
        if !ip.is_private() {
            return Err(io::Error::other("Choose a private IPv4 address."));
        }
        let addr = SocketAddrV4::new(ip, PORT);
        let listener = TcpListener::bind(addr).await?;
        let mut secret = [0; 32];
        getrandom::fill(&mut secret).map_err(io::Error::other)?;
        Self::start(
            listener,
            wire::Limits::default(),
            addr,
            identity,
            destination,
            Access::Manual(URL_SAFE_NO_PAD.encode(secret)),
        )
    }

    pub async fn shared(identity: Identity, destination: Arc<dyn Destination>) -> io::Result<Self> {
        let ip = identity
            .shared_address
            .filter(|ip| ip.is_private() && identity.paired())
            .ok_or(io::ErrorKind::PermissionDenied)?;
        let addr = SocketAddrV4::new(ip, CLIPBOARD_PORT);
        Self::start(
            TcpListener::bind(addr).await?,
            wire::Limits::default(),
            addr,
            identity,
            destination,
            Access::Clipboard(ip),
        )
    }

    fn start(
        incoming: impl wire::Incoming,
        limits: wire::Limits,
        addr: SocketAddrV4,
        identity: Identity,
        destination: Arc<dyn Destination>,
        access: Access,
    ) -> io::Result<Self> {
        let qr = if let Access::Manual(invite) = &access {
            let pin = URL_SAFE_NO_PAD.encode(Sha256::digest(&identity.cert));
            let payload = format!("nearside:1:{}:{}:{pin}:{invite}", addr.ip(), addr.port());
            let image = QrCode::new(payload)
                .map_err(io::Error::other)?
                .render::<svg::Color>()
                .build();
            format!("data:image/svg+xml;base64,{}", STANDARD.encode(image))
        } else {
            String::new()
        };
        let tls = identity.tls()?;
        let panel = Arc::new(Mutex::new(Panel {
            paired: identity.peer.is_some(),
            ..Default::default()
        }));
        let expires = Instant::now() + TTL;
        let publishing = Arc::default();
        let session = wire::Session {
            limits,
            identity: Mutex::new(identity),
            access,
            expires,
            panel: panel.clone(),
            destination,
            publishing: Arc::clone(&publishing),
            slot: Default::default(),
        };
        let worker = tokio::spawn(wire::listen(incoming, tls, Arc::new(session)));
        Ok(Self {
            worker,
            panel,
            publishing,
            qr,
            expires,
        })
    }

    pub fn verified(&self) -> bool {
        self.panel.lock().unwrap().verified
    }

    pub fn view(&self) -> View {
        let mut state = self.panel.lock().unwrap();
        state.expire();
        if let Some(p) = &state.prompt {
            if let Some(item) = &p.item {
                return View::Incoming {
                    id: p.id,
                    item: item.clone(),
                };
            }
            return View::Confirm {
                id: p.id,
                code: p.code.clone().unwrap_or_default(),
            };
        }
        if let Some(p) = &state.progress {
            return View::Progress {
                id: p.id,
                sent: p.sent,
                total: p.total,
                receiving: p.receiving,
            };
        }
        if state.busy {
            return View::Busy;
        }
        if let Some(reason) = state.stopped {
            return View::Stopped { reason };
        }
        if self.worker.is_finished() || (!state.paired && Instant::now() >= self.expires) {
            return View::Expired;
        }
        if !state.paired {
            return View::Pair {
                qr: self.qr.clone(),
                seconds: remaining(self.expires),
            };
        }
        if let Some(offer) = &state.offer {
            return View::Offering {
                item: offer.item.clone(),
                connected: state.updates.receiver_count() > 0,
                seconds: remaining(offer.expires),
            };
        }
        View::Ready {
            connected: state.updates.receiver_count() > 0,
            message: state.message.clone(),
        }
    }

    pub fn answer(&self, id: u64, allow: bool) -> Result<(), &'static str> {
        let mut state = self.panel.lock().unwrap();
        if state.prompt.as_ref().map(|p| p.id) != Some(id) {
            return Err("This request has expired.");
        }
        let prompt = state.prompt.take().unwrap();
        prompt
            .answer
            .send(allow)
            .map_err(|_| "This request has expired.")
    }

    pub fn offer(&self, offer: Offer) -> Result<(), &'static str> {
        let mut state = self.panel.lock().unwrap();
        state.expire();
        if !state.paired || state.busy || state.offer.is_some() || self.worker.is_finished() {
            return Err("Finish the current transfer first.");
        }
        state.offer = Some(offer);
        state.updates.send_replace(());
        state.message = None;
        Ok(())
    }

    pub fn cancel_file(&self, id: u64) -> Result<(), &'static str> {
        let mut state = self.panel.lock().unwrap();
        let Some(progress) = state.progress.take_if(|p| p.id == id) else {
            return Err("This transfer already ended.");
        };
        progress
            .cancel
            .send(())
            .map_err(|_| "This transfer already ended.")
    }

    pub fn cancel_offer(&self) {
        let mut state = self.panel.lock().unwrap();
        state.offer = None;
        state.updates.send_replace(());
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        // A clipboard write that already started ends first. None can start afterwards.
        let _publishing = self
            .publishing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.panel.lock().unwrap().closed = true;
        self.worker.abort();
    }
}

#[cfg(test)]
mod tests;
