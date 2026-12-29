use super::*;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
};
use subtle::ConstantTimeEq;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    sync::OwnedMutexGuard,
    task::JoinSet,
    time::timeout,
};
use tokio_rustls::server::TlsStream;

/// Source of connections. Tests replace it to inject listener failures.
pub(super) trait Incoming: Send + 'static {
    fn accept(&mut self) -> impl Future<Output = io::Result<(TcpStream, SocketAddr)>> + Send;
}

impl Incoming for TcpListener {
    async fn accept(&mut self) -> io::Result<(TcpStream, SocketAddr)> {
        TcpListener::accept(self).await
    }
}

/// Decides whether to keep listening after a failed accept.
#[derive(Default)]
pub(super) struct Failures(u32);

impl Failures {
    /// Pause before the next attempt, or `None` when the listener is unusable.
    pub(super) fn pause(&mut self, error: &io::Error) -> Option<Duration> {
        // A peer that resets its own connection says nothing about the listener,
        // so it must not be able to end it.
        if matches!(
            error.kind(),
            io::ErrorKind::ConnectionReset
                | io::ErrorKind::ConnectionAborted
                | io::ErrorKind::Interrupted
        ) {
            return Some(Duration::from_millis(20));
        }
        self.0 += 1;
        (self.0 < 8).then(|| Duration::from_millis((25 << self.0).min(1000)))
    }
}

/// Bounds for each phase of a connection. Consent has its own limit in `Session::approve`.
#[derive(Clone, Copy)]
pub(super) struct Limits {
    /// Handshake and first request, before the peer is authenticated
    pub(super) setup: Duration,
    /// Waiting for another transfer to finish
    pub(super) turn: Duration,
    /// Moving one chunk of content
    pub(super) idle: Duration,
    /// Confirming delivery, which can include data still buffered by the network
    pub(super) confirm: Duration,
    /// Fixed part of the limit for all content of an item
    pub(super) grace: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            setup: Duration::from_secs(5),
            turn: Duration::from_secs(5),
            idle: Duration::from_secs(30),
            confirm: Duration::from_secs(120),
            grace: Duration::from_secs(300),
        }
    }
}

impl Limits {
    /// A peer that keeps trickling data still has to average 64 KiB/s after the grace period.
    pub(super) fn content(&self, size: u64) -> Duration {
        self.grace + Duration::from_secs(size / 65536)
    }
}

/// Copies exactly `total` bytes. Fails when a chunk stalls or the whole copy takes too long.
async fn copy(
    source: &mut (impl AsyncRead + Unpin),
    target: &mut (impl AsyncWrite + Unpin),
    total: u64,
    limits: &Limits,
    mut progress: impl FnMut(u64),
) -> io::Result<()> {
    timeout(limits.content(total), async {
        let mut buffer = vec![0; total.min(65536) as usize];
        let mut sent = 0;
        while sent < total {
            let count = buffer.len().min((total - sent) as usize);
            timeout(limits.idle, async {
                source.read_exact(&mut buffer[..count]).await?;
                target.write_all(&buffer[..count]).await
            })
            .await??;
            sent += count as u64;
            progress(sent);
        }
        timeout(limits.idle, target.flush()).await?
    })
    .await?
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Pair { invite: String, token: String },
    Watch { token: String },
    Get { token: String, offer: Option<u64> },
    Put { token: String, item: Item },
    Pull { token: String, kind: Kind },
    Push { token: String, item: Item },
    Done,
}

fn invalid() -> io::Error {
    io::Error::other("Invalid transfer request")
}

async fn read(stream: &mut (impl AsyncRead + Unpin)) -> io::Result<Request> {
    let len = stream.read_u32().await?;
    if !(1..=4096).contains(&len) {
        return Err(invalid());
    }
    let mut bytes = vec![0; len as usize];
    stream.read_exact(&mut bytes).await?;
    serde_json::from_slice(&bytes).map_err(|_| invalid())
}

async fn reply(stream: &mut (impl AsyncWrite + Unpin), message: Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(&message)?;
    // A peer that stops reading can block even a short reply.
    timeout(Duration::from_secs(5), async {
        stream.write_u32(bytes.len() as u32).await?;
        stream.write_all(&bytes).await?;
        stream.flush().await
    })
    .await?
}

// A failed acknowledgement cannot undo a saved file or a clipboard update.
pub(super) async fn confirm_receipt(
    stream: &mut (impl AsyncWrite + Unpin),
    mut message: String,
) -> String {
    if reply(stream, json!({"status":"ok"})).await.is_err() {
        message.push_str(" Couldn’t send confirmation to your device.");
    }
    message
}

async fn refuse(stream: &mut (impl AsyncWrite + Unpin), status: &str) {
    if reply(stream, json!({"status":status})).await.is_ok() {
        let _ = timeout(Duration::from_secs(1), stream.shutdown()).await;
    }
}

fn token_hash(token: &str) -> io::Result<[u8; 32]> {
    let bytes = URL_SAFE_NO_PAD.decode(token).map_err(|_| invalid())?;
    if bytes.len() != 32 {
        return Err(invalid());
    }
    Ok(Sha256::digest(bytes).into())
}

fn authenticated(identity: &Identity, token: &str) -> bool {
    matches!((identity.peer,token_hash(token)), (Some(expected),Ok(actual)) if bool::from(expected.ct_eq(&actual)))
}

pub(super) struct Session {
    pub(super) limits: Limits,
    pub(super) identity: Mutex<Identity>,
    pub(super) access: Access,
    pub(super) expires: Instant,
    pub(super) panel: Arc<Mutex<Panel>>,
    pub(super) destination: Arc<dyn Destination>,
    /// Held while writing to the clipboard, so closing the panel can wait for it.
    /// The panel lock stays free for status requests.
    pub(super) publishing: Arc<Mutex<()>>,
    /// Held by the one connection that may prompt or transfer
    pub(super) slot: Arc<tokio::sync::Mutex<()>>,
}

/// A connection whose first request passed the credential check.
enum Admitted {
    Watch(TlsStream<TcpStream>),
    Transfer(TlsStream<TcpStream>, Request, OwnedMutexGuard<()>),
}

// Handshakes are the only work an unpaired peer can cause. One address cannot
// take every place, and a full set delays new connections instead of failing them.
const HANDSHAKES: usize = 16;
const HANDSHAKES_PER_PEER: usize = 4;

pub(super) async fn listen(mut incoming: impl Incoming, tls: TlsAcceptor, session: Arc<Session>) {
    // Dropping these sets cancels their connections with the listener.
    let mut handshakes = JoinSet::new();
    let mut peers = HashMap::new();
    let mut transfer = JoinSet::new();
    // One foreground companion can observe offers without occupying the transfer slot.
    let mut observer = JoinSet::new();
    let mut failures = Failures::default();
    let mut resume = Instant::now();
    let stopped = loop {
        if transfer.is_empty() && session.invitation_expired() {
            break None;
        }
        session.panel.lock().unwrap().expire();
        let accept = async {
            tokio::time::sleep_until(resume.into()).await;
            incoming.accept().await
        };
        tokio::select! {
            accepted = accept, if handshakes.len() < HANDSHAKES => match accepted {
                Ok((socket, peer)) => {
                    failures = Failures::default();
                    let ip = peer.ip();
                    let local = matches!(ip, IpAddr::V4(ip) if ip.is_private() || ip.is_loopback());
                    let open = peers.values().filter(|&&other| other == ip).count();
                    if local && open < HANDSHAKES_PER_PEER {
                        let task = handshakes.spawn(session.clone().admit(tls.clone(), socket));
                        peers.insert(task.id(), ip);
                    }
                }
                Err(error) => match failures.pause(&error) {
                    Some(pause) => resume = Instant::now() + pause,
                    None => break Some(
                        "Windows stopped accepting connections. Check your network, then start Transfers again.",
                    ),
                },
            },
            Some(finished) = handshakes.join_next_with_id() => {
                let (id, admitted) = match finished {
                    Ok(finished) => finished,
                    Err(error) => (error.id(), None),
                };
                peers.remove(&id);
                match admitted {
                    Some(Admitted::Watch(stream)) => {
                        observer.shutdown().await;
                        let mut state = session.panel.lock().unwrap();
                        state.verified = true;
                        let changes = state.updates.subscribe();
                        observer.spawn(watch_offers(stream, session.panel.clone(), changes));
                    }
                    Some(Admitted::Transfer(stream, request, slot)) => {
                        transfer.spawn(session.clone().serve(stream, request, slot));
                    }
                    None => {}
                }
            },
            Some(finished) = transfer.join_next() => if finished.is_err() {
                break Some("Transfers stopped unexpectedly. Start again when ready.");
            },
            _ = tokio::time::sleep(Duration::from_secs(1)) => {},
        }
    };
    // Let an accepted transfer finish even though no new one can start.
    while transfer.join_next().await.is_some() {}
    if stopped.is_some() {
        let mut state = session.panel.lock().unwrap();
        state.busy = false;
        state.prompt = None;
        state.progress = None;
        state.offer = None;
        state.stopped = stopped;
    }
}

async fn watch_offers(
    mut stream: impl AsyncRead + AsyncWrite + Unpin,
    panel: Arc<Mutex<Panel>>,
    mut changes: tokio::sync::watch::Receiver<()>,
) -> io::Result<()> {
    loop {
        let (message, delay) = {
            let mut state = panel.lock().unwrap();
            if state.closed {
                return Ok(());
            }
            state.expire();
            changes.borrow_and_update();
            let heartbeat = Duration::from_secs(10);
            match &state.offer {
                Some(offer) => (
                    json!({"status":"available", "offer":offer.id, "item":offer.item}),
                    heartbeat.min(offer.expires.saturating_duration_since(Instant::now())),
                ),
                None => (json!({"status":"idle"}), heartbeat),
            }
        };
        reply(&mut stream, message).await?;
        tokio::select! {
            _ = stream.read_u8() => return Ok(()),
            _ = changes.changed() => {},
            _ = tokio::time::sleep(delay) => {},
        }
    }
}

impl Session {
    fn invitation_expired(&self) -> bool {
        self.identity.lock().unwrap().peer.is_none() && Instant::now() >= self.expires
    }

    /// Whether the request carries the invitation or the credential of the paired phone.
    fn admits(&self, request: &Request) -> bool {
        let identity = self.identity.lock().unwrap();
        match (&self.access, request) {
            (Access::Manual(secret), Request::Pair { invite, .. }) => {
                identity.peer.is_none()
                    && Instant::now() < self.expires
                    && bool::from(secret.as_bytes().ct_eq(invite.as_bytes()))
            }
            (
                Access::Manual(_),
                Request::Watch { token } | Request::Get { token, .. } | Request::Put { token, .. },
            )
            | (Access::Clipboard(_), Request::Pull { token, .. } | Request::Push { token, .. }) => {
                authenticated(&identity, token)
            }
            _ => false,
        }
    }

    /// Limits a new peer to one handshake and one bounded request. Only an admitted
    /// request then waits for the transfer slot.
    async fn admit(self: Arc<Self>, tls: TlsAcceptor, socket: TcpStream) -> Option<Admitted> {
        let open = async {
            let mut stream = tls.accept(socket).await?;
            let request = read(&mut stream).await?;
            let admitted = self.admits(&request);
            if !admitted {
                refuse(&mut stream, "denied").await;
            }
            Ok::<_, io::Error>(admitted.then_some((stream, request)))
        };
        let (mut stream, request) = timeout(self.limits.setup, open).await.ok()?.ok()??;
        if matches!(request, Request::Watch { .. }) {
            return Some(Admitted::Watch(stream));
        }
        match timeout(self.limits.turn, self.slot.clone().lock_owned()).await {
            Ok(slot) => Some(Admitted::Transfer(stream, request, slot)),
            Err(_) => {
                refuse(&mut stream, "declined").await;
                None
            }
        }
    }

    async fn serve(
        self: Arc<Self>,
        mut stream: TlsStream<TcpStream>,
        request: Request,
        slot: OwnedMutexGuard<()>,
    ) {
        let result = self.handle(&mut stream, request).await;
        {
            let mut state = self.panel.lock().unwrap();
            if state.busy {
                state.busy = false;
                state.prompt = None;
                state.progress = None;
                state.message = Some(match result {
                    Ok(message) => message,
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => {
                        "Transfer cancelled. Select the item again to retry.".into()
                    }
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                        "Your device stopped responding. Check both devices and try again.".into()
                    }
                    _ => "Transfer interrupted. Check both devices and try again.".into(),
                });
            }
        }
        drop(slot);
        let _ = timeout(Duration::from_secs(1), stream.shutdown()).await;
    }

    async fn approve(
        &self,
        stream: &mut (impl AsyncRead + Unpin),
        code: Option<String>,
        item: Option<Item>,
    ) -> io::Result<bool> {
        let (answer, rx) = oneshot::channel();
        // Keep the ID exactly representable in JavaScript.
        let id = getrandom::u64().map_err(io::Error::other)? >> 11;
        let wait = if code.is_some() {
            self.expires.saturating_duration_since(Instant::now())
        } else {
            TTL
        };
        {
            let mut state = self.panel.lock().unwrap();
            state.expire();
            if state.closed || state.offer.is_some() {
                return Ok(false);
            }
            state.busy = true;
            state.prompt = Some(Prompt {
                id,
                code,
                item,
                answer,
            });
        }
        // The sender must wait for consent. EOF or early data invalidates this prompt.
        tokio::select! {
            biased;
            _ = stream.read_u8() => Err(invalid()),
            decision = timeout(wait, rx) => Ok(matches!(decision, Ok(Ok(true)))),
        }
    }

    async fn handle(
        &self,
        stream: &mut (impl AsyncRead + AsyncWrite + Unpin),
        request: Request,
    ) -> io::Result<String> {
        // Another phone may have paired while this request waited for the slot.
        if !self.admits(&request) {
            reply(stream, json!({"status":"denied"})).await?;
            return Err(invalid());
        }
        match request {
            Request::Pair { token, .. } => {
                let peer = token_hash(&token)?;
                let code = format!(
                    "{:06}",
                    getrandom::u32().map_err(io::Error::other)? % 1_000_000
                );
                reply(stream, json!({"status":"confirm","code":code})).await?;
                if !self.approve(stream, Some(code), None).await? || Instant::now() >= self.expires
                {
                    reply(stream, json!({"status":"declined"})).await?;
                    return Ok("Pairing declined.".into());
                }
                {
                    let mut state = self.panel.lock().unwrap();
                    if state.closed {
                        return Err(invalid());
                    }
                    let mut identity = self.identity.lock().unwrap();
                    identity.peer = Some(peer);
                    if let Err(e) = self.destination.remember(&identity) {
                        identity.peer = None;
                        return Err(e);
                    }
                    state.paired = true;
                    state.verified = true;
                }
                reply(stream, json!({"status":"ok"})).await?;
                Ok("Phone paired.".into())
            }
            Request::Get {
                offer: expected, ..
            } => {
                let offer = {
                    let mut state = self.panel.lock().unwrap();
                    state.expire();
                    state.verified = true;
                    // Legacy clients collect manually. A preview must only collect the exact item shown.
                    let offer = state
                        .offer
                        .take_if(|o| expected.is_none_or(|id| id == o.id));
                    if offer.is_some() {
                        state.updates.send_replace(());
                    }
                    state.busy = offer.is_some();
                    offer
                };
                let Some(offer) = offer else {
                    reply(stream, json!({"status":"empty"})).await?;
                    return Ok(String::new());
                };
                reply(stream, json!({"status":"item","item":offer.item})).await?;
                match offer.contents {
                    Contents::Clipboard(bytes) => {
                        copy(
                            &mut bytes.as_slice(),
                            stream,
                            offer.item.size,
                            &self.limits,
                            |_| {},
                        )
                        .await?
                    }
                    Contents::File(file) => {
                        let mut source = tokio::fs::File::from_std(file);
                        self.copy_file(&mut source, stream, offer.item.size, false)
                            .await?;
                    }
                }
                match timeout(self.limits.confirm, read(stream)).await {
                    Ok(Ok(Request::Done)) => Ok("Received on iPhone.".into()),
                    _ => Ok(
                        "Delivery wasn’t confirmed. Check your device before sending again.".into(),
                    ),
                }
            }
            Request::Put { item, .. } => {
                self.panel.lock().unwrap().verified = true;
                if item.validate().is_err() {
                    reply(stream, json!({"status":"invalid"})).await?;
                    return Err(invalid());
                }
                if !self.approve(stream, None, Some(item.clone())).await? {
                    reply(stream, json!({"status":"declined"})).await?;
                    return Ok("Transfer declined.".into());
                }
                reply(stream, json!({"status":"ready"})).await?;
                let message = self.receive(stream, item).await?;
                Ok(confirm_receipt(stream, message).await)
            }
            Request::Pull { kind, .. } => {
                let Access::Clipboard(address) = self.access else {
                    return Err(invalid());
                };
                let destination = self.destination.clone();
                let panel = self.panel.clone();
                let snapshot = tokio::task::spawn_blocking(move || {
                    if kind == Kind::File
                        || !destination.sharing_allowed(address)
                        || panel.lock().unwrap().closed
                    {
                        return None;
                    }
                    let offer = destination.read_clipboard(kind).ok()?;
                    (offer.item.kind == kind
                        && destination.sharing_allowed(address)
                        && !panel.lock().unwrap().closed)
                        .then_some(offer)
                })
                .await?;
                let Some(Offer {
                    item,
                    contents: Contents::Clipboard(bytes),
                    ..
                }) = snapshot
                else {
                    reply(stream, json!({"status":"empty"})).await?;
                    return Ok(String::new());
                };
                reply(stream, json!({"status":"item","item":item})).await?;
                // Stop a large image between chunks if the desktop locks or sharing is revoked.
                timeout(self.limits.content(item.size), async {
                    for chunk in bytes.chunks(65536) {
                        if !self.destination.unlocked() || self.panel.lock().unwrap().closed {
                            return Err(invalid());
                        }
                        timeout(self.limits.idle, stream.write_all(chunk)).await??;
                    }
                    timeout(self.limits.idle, stream.flush()).await?
                })
                .await??;
                Ok(String::new())
            }
            Request::Push { item, .. } => {
                if item.kind == Kind::File
                    || item.validate().is_err()
                    || !self.destination.unlocked()
                {
                    reply(stream, json!({"status":"invalid"})).await?;
                    return Err(invalid());
                }
                reply(stream, json!({"status":"ready"})).await?;
                let message = self.receive(stream, item).await?;
                Ok(confirm_receipt(stream, message).await)
            }
            Request::Watch { .. } | Request::Done => Err(invalid()),
        }
    }

    async fn copy_file(
        &self,
        source: &mut (impl AsyncRead + Unpin),
        target: &mut (impl AsyncWrite + Unpin),
        total: u64,
        receiving: bool,
    ) -> io::Result<()> {
        let (cancel, stopped) = oneshot::channel();
        let id = getrandom::u64().map_err(io::Error::other)? >> 11;
        self.panel.lock().unwrap().progress = Some(FileProgress {
            id,
            sent: 0,
            total,
            receiving,
            cancel,
        });
        let copy = copy(source, target, total, &self.limits, |sent| {
            if let Some(progress) = self.panel.lock().unwrap().progress.as_mut() {
                progress.sent = sent;
            }
        });
        tokio::select! {
            biased;
            _ = stopped => return Err(io::ErrorKind::Interrupted.into()),
            result = copy => result?,
        }
        // Linearize the last write against a simultaneous cancel before publishing a file.
        if self.panel.lock().unwrap().progress.take().is_none() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        Ok(())
    }

    async fn receive(
        &self,
        stream: &mut (impl AsyncRead + Unpin),
        item: Item,
    ) -> io::Result<String> {
        if let Some(name) = item.name {
            let folder = self.destination.folder()?;
            std::fs::create_dir_all(&folder)?;
            let temp = tempfile::NamedTempFile::new_in(&folder)?;
            let mut output = tokio::fs::File::from_std(temp.reopen()?);
            self.copy_file(stream, &mut output, item.size, true).await?;
            drop(output);
            let marked = self.destination.mark(temp.path())?;
            let state = self.panel.lock().unwrap();
            if state.closed {
                return Err(invalid());
            }
            let path = folder.join(format!(
                "Nearside-{:08x}-{name}",
                getrandom::u32().map_err(io::Error::other)?
            ));
            temp.persist_noclobber(path).map_err(|e| e.error)?;
            return Ok(if marked {
                "Saved in Downloads → Nearside."
            } else {
                "Saved in Downloads → Nearside. This drive can’t mark files as downloaded, so Windows may not warn before opening it."
            }
            .into());
        }
        let mut bytes = Vec::with_capacity(item.size as usize);
        copy(stream, &mut bytes, item.size, &self.limits, |_| {}).await?;
        if item.kind == Kind::Text && (bytes.contains(&0) || std::str::from_utf8(&bytes).is_err()) {
            return Err(invalid());
        }
        let destination = self.destination.clone();
        let panel = self.panel.clone();
        let publishing = self.publishing.clone();
        let shared = match self.access {
            Access::Manual(_) => None,
            Access::Clipboard(ip) => Some(ip),
        };
        tokio::task::spawn_blocking(move || {
            let publish = destination.clipboard(item.kind, bytes)?;
            let _publishing = publishing.lock().unwrap();
            if shared.is_some_and(|ip| !destination.sharing_allowed(ip))
                || panel.lock().unwrap().closed
            {
                return Err(invalid());
            }
            publish()
        })
        .await??;
        Ok("Copied to the Windows clipboard.".into())
    }
}
