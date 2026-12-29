use super::*;
use serde_json::{Value, json};
use std::net::SocketAddr;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{
    TlsConnector,
    client::TlsStream,
    rustls::{ClientConfig, RootCertStore, crypto::aws_lc_rs},
};

#[derive(Default)]
struct Desktop {
    shared: bool,
    locked: std::sync::atomic::AtomicBool,
    saved: Mutex<Vec<u8>>,
    copied: Arc<Mutex<Vec<u8>>>,
    decoding: Mutex<Option<Gate>>,
    directory: Option<PathBuf>,
    /// Outcome of marking a file, where `None` is a failure
    mark: Mutex<Vec<Option<bool>>>,
    marked: Mutex<Vec<Vec<u8>>>,
}
/// Holds a clipboard item in the decoding step.
struct Gate {
    reached: std::sync::mpsc::Sender<()>,
    release: std::sync::mpsc::Receiver<()>,
}
impl Destination for Desktop {
    fn unlocked(&self) -> bool {
        !self.locked.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn sharing_allowed(&self, _: Ipv4Addr) -> bool {
        self.shared && self.unlocked()
    }
    fn read_clipboard(&self, _: Kind) -> Result<Offer, &'static str> {
        assert!(self.shared);
        Offer::clipboard(Kind::Text, self.copied.lock().unwrap().clone())
    }
    fn remember(&self, id: &Identity) -> io::Result<()> {
        *self.saved.lock().unwrap() = serde_json::to_vec(id)?;
        Ok(())
    }
    fn clipboard(&self, _: Kind, bytes: Vec<u8>) -> io::Result<Publish> {
        if let Some(gate) = self.decoding.lock().unwrap().take() {
            gate.reached.send(()).unwrap();
            let _ = gate.release.recv();
        }
        let copied = self.copied.clone();
        Ok(Box::new(move || {
            *copied.lock().unwrap() = bytes;
            Ok(())
        }))
    }
    fn folder(&self) -> io::Result<PathBuf> {
        Ok(self.directory.clone().unwrap())
    }
    fn mark(&self, file: &Path) -> io::Result<bool> {
        let name = file.file_name().unwrap().to_str().unwrap();
        assert!(!name.contains("Nearside-"), "marked after publishing");
        self.marked.lock().unwrap().push(std::fs::read(file)?);
        let outcome = self.mark.lock().unwrap().pop().unwrap_or(Some(true));
        outcome.ok_or_else(|| io::ErrorKind::PermissionDenied.into())
    }
}

struct Client {
    addr: SocketAddr,
    tls: TlsConnector,
}
type Stream = TlsStream<TcpStream>;

impl Client {
    async fn start(identity: Identity, destination: Arc<Desktop>) -> (Server, Self) {
        Self::start_with(identity, destination, wire::Limits::default(), |listener| {
            listener
        })
        .await
    }
    async fn start_with<I: wire::Incoming>(
        identity: Identity,
        destination: Arc<Desktop>,
        limits: wire::Limits,
        incoming: impl FnOnce(TcpListener) -> I,
    ) -> (Server, Self) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let SocketAddr::V4(local) = addr else {
            unreachable!()
        };
        let mut roots = RootCertStore::empty();
        roots.add(identity.cert.clone().into()).unwrap();
        let config = ClientConfig::builder_with_provider(aws_lc_rs::default_provider().into())
            .with_protocol_versions(&[&TLS13])
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let access = if destination.shared {
            Access::Clipboard(Ipv4Addr::LOCALHOST)
        } else {
            Access::Manual("test-invitation".into())
        };
        let server = Server::start(
            incoming(listener),
            limits,
            local,
            identity,
            destination,
            access,
        )
        .unwrap();
        (
            server,
            Self {
                addr,
                tls: Arc::new(config).into(),
            },
        )
    }
    async fn request(&self, message: Value) -> Stream {
        let socket = TcpStream::connect(self.addr).await.unwrap();
        let mut stream = self
            .tls
            .connect("nearside.local".try_into().unwrap(), socket)
            .await
            .unwrap();
        send(&mut stream, message).await;
        stream
    }
}
async fn send(stream: &mut Stream, message: Value) {
    let bytes = serde_json::to_vec(&message).unwrap();
    stream.write_u32(bytes.len() as u32).await.unwrap();
    stream.write_all(&bytes).await.unwrap();
    stream.flush().await.unwrap();
}
async fn read(stream: &mut Stream) -> Value {
    let n = stream.read_u32().await.unwrap();
    assert!(n <= 4096);
    let mut data = vec![0; n as usize];
    stream.read_exact(&mut data).await.unwrap();
    serde_json::from_slice(&data).unwrap()
}

async fn wait(server: &Server, predicate: impl Fn(&View) -> bool) -> View {
    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            let view = server.view();
            if predicate(&view) {
                return view;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap()
}

fn paired() -> Identity {
    let mut identity = Identity::new().unwrap();
    identity.peer = Some(Sha256::digest([9; 32]).into());
    identity
}
fn token() -> String {
    URL_SAFE_NO_PAD.encode([9; 32])
}

#[tokio::test]
async fn requires_invitation_and_explicit_matching_confirmation_then_remembers_only_a_digest() {
    let pc = Arc::new(Desktop::default());
    let (server, client) = Client::start(Identity::new().unwrap(), pc.clone()).await;
    assert!(
        matches!(server.view(),View::Pair{qr, ..} if qr.starts_with("data:image/svg+xml;base64,"))
    );
    let pair = |invite: &str| json!({"action":"pair","invite":invite,"token":token()});
    let mut unauthorized = client.request(pair("wrong")).await;
    assert_eq!(read(&mut unauthorized).await["status"], "denied");
    for approve in [false, true] {
        let mut stream = client.request(pair("test-invitation")).await;
        let reply = read(&mut stream).await;
        let View::Confirm { id, code } = wait(&server, |s| matches!(s, View::Confirm { .. })).await
        else {
            unreachable!()
        };
        assert_eq!(reply["code"], code);
        assert!(server.answer(id + 1, true).is_err());
        assert!(pc.saved.lock().unwrap().is_empty());
        server.answer(id, approve).unwrap();
        assert_eq!(
            read(&mut stream).await["status"],
            if approve { "ok" } else { "declined" }
        );
    }
    let mut replay = client.request(pair("test-invitation")).await;
    assert_eq!(read(&mut replay).await["status"], "denied");
    drop(server);
    let saved: Identity = serde_json::from_slice(&pc.saved.lock().unwrap()).unwrap();
    assert_eq!(saved.peer, paired().peer);
    let (_server, client) = Client::start(saved, pc).await;
    let mut stream = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(read(&mut stream).await["status"], "empty");
}

#[tokio::test]
async fn only_the_paired_phone_can_collect_a_fresh_single_use_offer() {
    let (server, client) = Client::start(paired(), Arc::default()).await;
    let text = "Grüezi 👋\n💬".as_bytes();
    let mut expired = Offer::clipboard(Kind::Text, text.to_vec()).unwrap();
    expired.expires = Instant::now();
    server.offer(expired).unwrap();
    let get = || json!({"action":"get","token":token()});
    let mut stream = client.request(get()).await;
    assert_eq!(read(&mut stream).await["status"], "empty");
    server
        .offer(Offer::clipboard(Kind::Text, text.to_vec()).unwrap())
        .unwrap();
    let mut wrong = client
        .request(json!({"action":"get","token":URL_SAFE_NO_PAD.encode([7;32])}))
        .await;
    assert_eq!(read(&mut wrong).await["status"], "denied");
    let mut stream = client.request(get()).await;
    assert_eq!(read(&mut stream).await["item"]["size"], text.len());
    let mut data = vec![0; text.len()];
    stream.read_exact(&mut data).await.unwrap();
    assert_eq!(data, text);
    send(&mut stream, json!({"action":"done"})).await;
    let mut again = client.request(get()).await;
    assert_eq!(read(&mut again).await["status"], "empty");
}

#[tokio::test]
async fn incoming_transfers_require_approval_and_never_publish_partial_files() {
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Desktop {
        directory: Some(dir.path().into()),
        ..Default::default()
    });
    let (server, client) = Client::start(paired(), pc.clone()).await;
    for (kind, allow, complete) in [
        ("text", false, true),
        ("text", true, true),
        ("file", true, false),
        ("file", true, true),
    ] {
        let mut stream=client.request(json!({"action":"put","token":token(),"item":{"kind":kind,"name":(kind=="file").then_some("sample.mov"),"size":5}})).await;
        let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
        else {
            unreachable!()
        };
        server.answer(id, allow).unwrap();
        if !allow {
            assert_eq!(read(&mut stream).await["status"], "declined");
            assert!(pc.copied.lock().unwrap().is_empty());
            continue;
        }
        assert_eq!(read(&mut stream).await["status"], "ready");
        if !complete {
            stream.write_all(b"hi").await.unwrap();
            stream.shutdown().await.unwrap();
            wait(&server, |s| matches!(s, View::Ready { .. })).await;
            assert_eq!(dir.path().read_dir().unwrap().count(), 0);
            continue;
        }
        stream.write_all(b"hello").await.unwrap();
        assert_eq!(read(&mut stream).await["status"], "ok");
    }
    assert_eq!(&*pc.copied.lock().unwrap(), b"hello");
    let path = dir
        .path()
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(std::fs::read(path).unwrap(), b"hello");
}

fn file(name: &str) -> Item {
    Item {
        kind: Kind::File,
        size: 1,
        name: Some(name.into()),
    }
}

// The companion runs the same fixture in ios/Tests/ProtocolTests.swift.
#[test]
fn filename_rule_matches_the_list_shared_with_the_companion() {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Names {
        rejected_characters: Vec<[String; 2]>,
        accepted: Vec<String>,
        rejected: Vec<String>,
    }
    let names: Names = serde_json::from_str(include_str!("names.json")).unwrap();
    for name in &names.accepted {
        assert!(file(name).validate().is_ok(), "{name:?}");
    }
    for name in &names.rejected {
        assert!(file(name).validate().is_err(), "{name:?}");
    }
    let ranges: Vec<_> = names
        .rejected_characters
        .iter()
        .map(|range| {
            let [first, last] = range
                .each_ref()
                .map(|n| u32::from_str_radix(n, 16).unwrap());
            first..=last
        })
        .collect();
    // Every plane that has assigned characters
    for c in ('\0'..='\u{3ffff}').chain('\u{e0000}'..='\u{effff}') {
        let rejected = ranges.iter().any(|range| range.contains(&(c as u32)));
        assert_eq!(safe_name(&format!("a{c}b")), !rejected, "{c:?}");
    }
}

#[test]
fn rejects_oversized_payloads() {
    for kind in [Kind::File, Kind::Png, Kind::Text] {
        assert!(
            Item {
                kind,
                size: u64::MAX,
                name: None
            }
            .validate()
            .is_err()
        );
    }
}

#[tokio::test]
async fn closing_during_confirmation_revokes_the_invitation() {
    let pc = Arc::new(Desktop::default());
    let (server, client) = Client::start(Identity::new().unwrap(), pc.clone()).await;
    let mut stream = client
        .request(json!({"action":"pair","invite":"test-invitation","token":token()}))
        .await;
    assert_eq!(read(&mut stream).await["status"], "confirm");
    wait(&server, |s| matches!(s, View::Confirm { .. })).await;
    drop(server);
    let result = tokio::time::timeout(Duration::from_secs(2), stream.read_u32())
        .await
        .unwrap();
    assert!(result.is_err());
    assert!(pc.saved.lock().unwrap().is_empty());
}

#[tokio::test]
async fn file_offer_keeps_the_selected_bytes_until_collection() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.txt");
    let (server, client) = Client::start(paired(), Arc::default()).await;
    std::fs::write(&path, b"first").unwrap();
    server.offer(Offer::file(&path).unwrap()).unwrap();
    std::fs::write(&path, b"edited after offer").unwrap();

    let mut stream = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(
        read(&mut stream).await["item"],
        json!({"kind":"file","name":"notes.txt","size":5})
    );
    let mut bytes = [0; 5];
    stream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"first");
    send(&mut stream, json!({"action":"done"})).await;
    wait(
        &server,
        |s| matches!(s, View::Ready {message:Some(m), ..} if m == "Received on iPhone."),
    )
    .await;
}

#[tokio::test]
async fn cancelled_files_are_unavailable_and_large_files_are_streamed_intact() {
    use std::io::Write;
    let (server, client) = Client::start(paired(), Arc::default()).await;
    let mut file = tempfile::Builder::new()
        .prefix("sample")
        .tempfile()
        .unwrap();
    let content = vec![37; 512 * 1024 + 5];
    file.write_all(&content).unwrap();
    let get = || json!({"action":"get","token":token()});
    server.offer(Offer::file(file.path()).unwrap()).unwrap();
    server.cancel_offer();
    let mut empty = client.request(get()).await;
    assert_eq!(read(&mut empty).await["status"], "empty");
    server.offer(Offer::file(file.path()).unwrap()).unwrap();
    let mut stream = client.request(get()).await;
    assert_eq!(read(&mut stream).await["item"]["size"], content.len());
    let mut received = vec![0; content.len()];
    stream.read_exact(&mut received).await.unwrap();
    assert_eq!(received, content);
    send(&mut stream, json!({"action":"done"})).await;
    wait(&server, |s| {
        matches!(
            s,
            View::Ready {
                message: Some(_),
                ..
            }
        )
    })
    .await;
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn apple_network_client_checks_pin_and_transfers_in_both_directions() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let executable = dir.path().join("interop");
    let compiled = Command::new("swiftc")
        .args([
            "../ios/Nearside/Protocol.swift",
            "../ios/Nearside/SharedFile.swift",
            "../ios/Nearside/Channel.swift",
            "../ios/Tests/Interop.swift",
            "-o",
        ])
        .arg(&executable)
        .status()
        .unwrap();
    assert!(compiled.success());
    let identity = paired();
    let pin = URL_SAFE_NO_PAD.encode(Sha256::digest(&identity.cert));
    let (_shared, shortcut) = Client::start(
        identity.clone(),
        Arc::new(Desktop {
            shared: true,
            ..Default::default()
        }),
    )
    .await;
    let shared_port = shortcut.addr.port().to_string();
    let sample = dir.path().join("sample.mov");
    let payload: Vec<u8> = (0u8..=255).cycle().take(262_147).collect();
    std::fs::write(&sample, &payload).unwrap();
    let received = dir.path().join("received");
    let pc = Arc::new(Desktop {
        directory: Some(received.clone()),
        ..Default::default()
    });
    let (server, client) = Client::start(identity, pc.clone()).await;
    // A desktop with another filename rule could offer this.
    server
        .offer(Offer {
            id: 7,
            item: file("bad:name"),
            contents: Contents::Clipboard(b"x".to_vec()),
            expires: Instant::now() + TTL,
        })
        .unwrap();
    let port = client.addr.port().to_string();
    let child = tokio::task::spawn_blocking(move || {
        Command::new(executable)
            .args([port, pin])
            .arg(sample)
            .arg(shared_port)
            .status()
            .unwrap()
    });
    tokio::time::timeout(Duration::from_secs(20), async {
        while !matches!(server.view(), View::Ready { .. }) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    server
        .offer(Offer::clipboard(Kind::Text, "Grüezi 👋".as_bytes().to_vec()).unwrap())
        .unwrap();
    for kind in [Kind::Text, Kind::File] {
        let View::Incoming { id, item } =
            wait(&server, |s| matches!(s, View::Incoming { .. })).await
        else {
            unreachable!()
        };
        assert_eq!(item.kind, kind);
        server.answer(id, true).unwrap();
    }
    assert!(child.await.unwrap().success());
    assert_eq!(
        &*pc.copied.lock().unwrap(),
        "Hello from Swift ✨".as_bytes()
    );
    let saved = received.read_dir().unwrap().next().unwrap().unwrap().path();
    assert_eq!(std::fs::read(saved).unwrap(), payload);
}

#[tokio::test]
async fn cancelled_phone_releases_the_prompt_without_waiting_for_timeout() {
    let (server, client) = Client::start(paired(), Arc::default()).await;
    let mut socket = client
        .request(json!({"action":"put","token":token(),"item":{"kind":"text","size":8}}))
        .await;
    let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
    else {
        unreachable!()
    };
    socket.shutdown().await.unwrap();
    wait(&server, |s| matches!(s, View::Ready { .. })).await;
    assert!(server.answer(id, true).is_err());
    let mut again = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(read(&mut again).await["status"], "empty");
}

#[tokio::test]
async fn cancelling_an_inflight_file_revokes_only_that_transfer_and_discards_partial_data() {
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Desktop {
        directory: Some(dir.path().into()),
        ..Default::default()
    });
    let (server, client) = Client::start(paired(), pc).await;
    let mut stream = client.request(json!({"action":"put","token":token(),"item":{"kind":"file","name":"video.mov","size":131072}})).await;
    let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
    else {
        unreachable!()
    };
    server.answer(id, true).unwrap();
    assert_eq!(read(&mut stream).await["status"], "ready");
    stream.write_all(&vec![5; 65536]).await.unwrap();
    stream.flush().await.unwrap();
    let View::Progress { id, .. } = wait(&server, |s| {
        matches!(
            s,
            View::Progress {
                sent: 65536,
                total: 131072,
                receiving: true,
                ..
            }
        )
    })
    .await
    else {
        unreachable!()
    };
    assert!(server.cancel_file(id + 1).is_err());
    server.cancel_file(id).unwrap();
    wait(
        &server,
        |s| matches!(s,View::Ready{message:Some(m), ..} if m.contains("cancelled")),
    )
    .await;
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    assert!(server.cancel_file(id).is_err());
    server
        .offer(Offer::clipboard(Kind::Text, b"retry".to_vec()).unwrap())
        .unwrap();
}

#[test]
fn prioritizes_the_active_adapter_without_guessing_from_the_prefix() {
    let virtual_ip = Ipv4Addr::new(172, 23, 48, 1);
    let home = Ipv4Addr::new(192, 168, 1, 160);
    let office = Ipv4Addr::new(10, 0, 0, 1);
    assert_eq!(
        rank_addresses(vec![
            (virtual_ip, false),
            (office, false),
            (home, true),
            (Ipv4Addr::LOCALHOST, true),
            (home, false),
            (Ipv4Addr::new(8, 8, 8, 8), true),
        ]),
        vec![home, office, virtual_ip]
    );
    assert_eq!(
        rank_addresses(vec![(office, false), (virtual_ip, true)]),
        vec![virtual_ip, office]
    );
}

#[tokio::test]
async fn paired_observer_sees_only_metadata_and_cannot_collect_a_replacement_by_mistake() {
    let (server, client) = Client::start(paired(), Arc::default()).await;
    let mut wrong = client
        .request(json!({"action":"watch","token":"wrong"}))
        .await;
    assert_eq!(read(&mut wrong).await["status"], "denied");
    assert!(!server.verified());
    let mut watch = client
        .request(json!({"action":"watch","token":token()}))
        .await;
    assert_eq!(read(&mut watch).await["status"], "idle");
    assert!(server.verified());
    assert!(matches!(
        server.view(),
        View::Ready {
            connected: true,
            ..
        }
    ));
    server
        .offer(Offer::clipboard(Kind::Text, b"secret".to_vec()).unwrap())
        .unwrap();
    let preview = read(&mut watch).await;
    let id = preview["offer"].as_u64().unwrap();
    assert_eq!(
        preview,
        json!({"status":"available","offer":id,"item":{"kind":"text","name":null,"size":6}})
    );
    server.cancel_offer();
    assert_eq!(read(&mut watch).await["status"], "idle");
    server
        .offer(Offer::clipboard(Kind::Text, b"second".to_vec()).unwrap())
        .unwrap();
    let replacement = read(&mut watch).await;
    let mut stale = client
        .request(json!({"action":"get","token":token(),"offer":id}))
        .await;
    assert_eq!(read(&mut stale).await["status"], "empty");
    let mut current = client
        .request(json!({"action":"get","token":token(),"offer":replacement["offer"]}))
        .await;
    assert_eq!(read(&mut current).await["status"], "item");
    let mut bytes = [0; 6];
    current.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"second");
    send(&mut current, json!({"action":"done"})).await;
    assert_eq!(read(&mut watch).await["status"], "idle");
    drop(server);
    assert!(
        tokio::time::timeout(Duration::from_secs(1), watch.read_u8())
            .await
            .unwrap()
            .is_err()
    );
}

/// Fails a number of times before accepting real connections.
struct Unreliable {
    listener: TcpListener,
    errors: Vec<io::ErrorKind>,
}
impl wire::Incoming for Unreliable {
    async fn accept(&mut self) -> io::Result<(TcpStream, SocketAddr)> {
        match self.errors.pop() {
            Some(kind) => Err(kind.into()),
            None => TcpListener::accept(&self.listener).await,
        }
    }
}

#[tokio::test]
async fn listener_survives_transient_accept_errors() {
    let mut errors = vec![io::ErrorKind::ConnectionReset; 20];
    errors.extend([io::ErrorKind::OutOfMemory; 2]);
    let (server, client) = Client::start_with(
        paired(),
        Arc::default(),
        wire::Limits::default(),
        |listener| Unreliable { listener, errors },
    )
    .await;
    let mut stream = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(read(&mut stream).await["status"], "empty");
    assert!(matches!(server.view(), View::Ready { .. }));
}

#[tokio::test]
async fn persistent_accept_errors_stop_with_a_reason_instead_of_expiring() {
    let mut failures = wire::Failures::default();
    let reset = io::ErrorKind::ConnectionReset.into();
    let broken = io::ErrorKind::OutOfMemory.into();
    // Peers cannot end the listener, however often they reset their connections.
    assert!((0..1000).all(|_| failures.pause(&reset).is_some_and(|pause| !pause.is_zero())));
    let pauses: Vec<_> = std::iter::from_fn(|| failures.pause(&broken)).collect();
    assert_eq!(pauses.len(), 7);
    assert!(pauses.is_sorted() && !pauses[0].is_zero());

    let (server, _client) = Client::start_with(
        paired(),
        Arc::default(),
        wire::Limits::default(),
        |listener| Unreliable {
            listener,
            errors: vec![io::ErrorKind::OutOfMemory; 8],
        },
    )
    .await;
    server
        .offer(Offer::clipboard(Kind::Text, b"secret".to_vec()).unwrap())
        .unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        while !matches!(server.view(), View::Stopped { reason } if reason.contains("network")) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert!(server.panel.lock().unwrap().offer.is_none());
}

#[test]
fn the_overall_limit_grows_with_the_item() {
    let limits = wire::Limits::default();
    assert_eq!(limits.content(1).as_secs(), 300);
    assert_eq!(limits.content(256 * 1024 * 1024).as_secs(), 300 + 4096);
}

#[tokio::test]
async fn authenticated_peers_are_cut_off_when_they_stall_or_trickle() {
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Desktop {
        directory: Some(dir.path().into()),
        ..Default::default()
    });
    let brief = Duration::from_millis(300);
    let limits = wire::Limits {
        idle: brief,
        confirm: brief,
        ..Default::default()
    };
    let (server, client) = Client::start_with(paired(), pc.clone(), limits, |l| l).await;
    let stalled = |s: &View| matches!(s, View::Ready{message:Some(m), ..} if m.contains("stopped responding"));
    for (kind, name) in [("file", Some("video.mov")), ("text", None)] {
        let mut stream = client.request(json!({"action":"put","token":token(),"item":{"kind":kind,"name":name,"size":200_000}})).await;
        let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
        else {
            unreachable!()
        };
        // Waiting for consent does not count against the transfer.
        tokio::time::sleep(brief * 2).await;
        server.answer(id, true).unwrap();
        assert_eq!(read(&mut stream).await["status"], "ready");
        stream.write_all(&[5; 100_000]).await.unwrap();
        wait(&server, stalled).await;
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        assert!(pc.copied.lock().unwrap().is_empty());
    }
    // Collects the item but never confirms it.
    server
        .offer(Offer::clipboard(Kind::Text, b"hello".to_vec()).unwrap())
        .unwrap();
    let mut stream = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(read(&mut stream).await["status"], "item");
    let mut bytes = [0; 5];
    stream.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"hello");
    wait(
        &server,
        |s| matches!(s, View::Ready {message:Some(m), ..} if m.contains("wasn’t confirmed")),
    )
    .await;

    // Each chunk arrives in time, but the whole item does not.
    let limits = wire::Limits {
        grace: brief,
        ..Default::default()
    };
    let (server, client) = Client::start_with(paired(), pc.clone(), limits, |l| l).await;
    let mut stream = client
        .request(json!({"action":"put","token":token(),"item":{"kind":"text","size":60_000}}))
        .await;
    let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
    else {
        unreachable!()
    };
    server.answer(id, true).unwrap();
    assert_eq!(read(&mut stream).await["status"], "ready");
    let trickle = async {
        while stream.write_all(b"x").await.is_ok() && stream.flush().await.is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::select! {
        _ = trickle => {},
        _ = wait(&server, stalled) => {},
    }
    wait(&server, stalled).await;
    assert!(pc.copied.lock().unwrap().is_empty());
}

#[tokio::test]
async fn silent_peers_cannot_hold_up_the_paired_phone() {
    let (server, client) = Client::start(paired(), Arc::default()).await;
    // Occupies every handshake this address is allowed, except one.
    let mut silent = Vec::new();
    for _ in 0..3 {
        silent.push(TcpStream::connect(client.addr).await.unwrap());
    }
    let request = async {
        let mut stream = client
            .request(json!({"action":"get","token":token()}))
            .await;
        read(&mut stream).await
    };
    let reply = tokio::time::timeout(Duration::from_secs(2), request)
        .await
        .unwrap();
    assert_eq!(reply["status"], "empty");
    drop(server);
}

#[tokio::test]
async fn one_address_has_a_fixed_number_of_handshakes_and_recovers_them() {
    let limits = wire::Limits {
        setup: Duration::from_millis(1500),
        ..Default::default()
    };
    let (_server, client) =
        Client::start_with(paired(), Arc::default(), limits, |listener| listener).await;
    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(TcpStream::connect(client.addr).await.unwrap());
    }
    // The fifth connection is closed at once, long before the handshake limit.
    let mut extra = TcpStream::connect(client.addr).await.unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(1), extra.read_u8()).await;
    assert!(closed.unwrap().is_err());
    for stream in &mut silent {
        let closed = tokio::time::timeout(Duration::from_secs(5), stream.read_u8()).await;
        assert!(closed.unwrap().is_err());
    }
    let mut stream = client
        .request(json!({"action":"get","token":token()}))
        .await;
    assert_eq!(read(&mut stream).await["status"], "empty");
}

#[tokio::test]
async fn a_second_request_cannot_replace_or_join_the_active_prompt() {
    let limits = wire::Limits {
        turn: Duration::from_millis(200),
        ..Default::default()
    };
    let pc = Arc::new(Desktop::default());
    let (server, client) =
        Client::start_with(paired(), pc.clone(), limits, |listener| listener).await;
    let put = || json!({"action":"put","token":token(),"item":{"kind":"text","size":5}});
    let mut first = client.request(put()).await;
    let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
    else {
        unreachable!()
    };
    let mut second = client.request(put()).await;
    assert_eq!(read(&mut second).await["status"], "declined");
    // Unpaired peers get an answer without waiting for the slot.
    let mut wrong = client
        .request(json!({"action":"put","token":"wrong","item":{"kind":"text","size":5}}))
        .await;
    assert_eq!(read(&mut wrong).await["status"], "denied");
    // The companion can start observing during a transfer.
    let mut watch = client
        .request(json!({"action":"watch","token":token()}))
        .await;
    assert_eq!(read(&mut watch).await["status"], "idle");
    assert!(matches!(server.view(), View::Incoming { id: current, .. } if current == id));
    server.answer(id, true).unwrap();
    assert_eq!(read(&mut first).await["status"], "ready");
    first.write_all(b"hello").await.unwrap();
    assert_eq!(read(&mut first).await["status"], "ok");
    assert_eq!(&*pc.copied.lock().unwrap(), b"hello");
}

#[tokio::test]
async fn only_one_of_two_phones_with_the_invitation_can_pair() {
    let (server, client) = Client::start(Identity::new().unwrap(), Arc::default()).await;
    let pair = |byte| json!({"action":"pair","invite":"test-invitation","token":URL_SAFE_NO_PAD.encode([byte;32])});
    let mut first = client.request(pair(1)).await;
    assert_eq!(read(&mut first).await["status"], "confirm");
    let mut second = client.request(pair(2)).await;
    let View::Confirm { id, .. } = wait(&server, |s| matches!(s, View::Confirm { .. })).await
    else {
        unreachable!()
    };
    server.answer(id, true).unwrap();
    assert_eq!(read(&mut first).await["status"], "ok");
    assert_eq!(read(&mut second).await["status"], "denied");
    assert!(matches!(server.view(), View::Ready { .. }));
}

#[tokio::test]
async fn decoding_keeps_the_panel_responsive_and_closing_prevents_the_copy() {
    use std::sync::mpsc::channel;
    for close in [false, true] {
        let (reached, decoding) = channel();
        let (finish, release) = channel();
        let pc = Arc::new(Desktop {
            decoding: Mutex::new(Some(Gate { reached, release })),
            ..Default::default()
        });
        let (server, client) = Client::start(paired(), pc.clone()).await;
        let mut stream = client
            .request(json!({"action":"put","token":token(),"item":{"kind":"png","size":5}}))
            .await;
        let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
        else {
            unreachable!()
        };
        server.answer(id, true).unwrap();
        assert_eq!(read(&mut stream).await["status"], "ready");
        stream.write_all(b"hello").await.unwrap();
        tokio::task::spawn_blocking(move || {
            decoding.recv_timeout(Duration::from_secs(3)).unwrap();
        })
        .await
        .unwrap();
        // Both would deadlock here if decoding held the panel lock.
        assert!(matches!(server.view(), View::Busy));
        assert!(pc.copied.lock().unwrap().is_empty());
        if close {
            let publishing = server.publishing.clone();
            drop(server);
            finish.send(()).unwrap();
            // The blocking task drops its handle when it is done.
            tokio::time::timeout(Duration::from_secs(3), async {
                while Arc::strong_count(&publishing) > 1 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await
            .unwrap();
            assert!(pc.copied.lock().unwrap().is_empty());
        } else {
            finish.send(()).unwrap();
            assert_eq!(read(&mut stream).await["status"], "ok");
            assert_eq!(&*pc.copied.lock().unwrap(), b"hello");
        }
    }
}

#[tokio::test]
async fn lost_confirmation_preserves_the_local_result_and_download_warning() {
    for message in [
        "Saved. This drive can’t mark files as downloaded.",
        "Copied to the Windows clipboard.",
    ] {
        let (mut stream, phone) = tokio::io::duplex(64);
        drop(phone);
        let shown = wire::confirm_receipt(&mut stream, message.into()).await;
        assert!(shown.starts_with(message));
        assert!(shown.contains("Couldn’t send confirmation"));
    }
}

#[tokio::test]
async fn received_files_are_marked_before_they_are_published() {
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Desktop {
        directory: Some(dir.path().into()),
        mark: Mutex::new(vec![None, Some(false), Some(true)]),
        ..Default::default()
    });
    let (server, client) = Client::start(paired(), pc.clone()).await;
    for (saved, message) in [
        (1, "Saved in Downloads → Nearside."),
        (2, "can’t mark"),
        (2, "interrupted"),
    ] {
        let mut stream = client.request(json!({"action":"put","token":token(),"item":{"kind":"file","name":"tool.exe","size":5}})).await;
        let View::Incoming { id, .. } = wait(&server, |s| matches!(s, View::Incoming { .. })).await
        else {
            unreachable!()
        };
        server.answer(id, true).unwrap();
        assert_eq!(read(&mut stream).await["status"], "ready");
        stream.write_all(b"hello").await.unwrap();
        let View::Ready {
            message: Some(shown),
            ..
        } = wait(&server, |s| matches!(s, View::Ready { .. })).await
        else {
            unreachable!()
        };
        assert!(shown.contains(message), "{shown}");
        assert_eq!(dir.path().read_dir().unwrap().count(), saved);
    }
    assert_eq!(*pc.marked.lock().unwrap(), vec![b"hello".to_vec(); 3]);
}

#[tokio::test]
async fn shortcuts_require_separate_consent_and_never_admit_files_or_pairing() {
    let identity = paired();
    assert!(identity.shared_address.is_none());
    assert!(
        Server::shared(identity, Arc::new(Desktop::default()))
            .await
            .is_err()
    );
    let pull = json!({"action":"pull","token":token(),"kind":"text"});
    let push = json!({"action":"push","token":token(),"item":{"kind":"text","size":5}});
    let (_manual, client) = Client::start(paired(), Arc::default()).await;
    for request in [pull.clone(), push.clone()] {
        assert_eq!(
            read(&mut client.request(request).await).await["status"],
            "denied"
        );
    }
    let pc = Arc::new(Desktop {
        shared: true,
        ..Default::default()
    });
    let (_server, client) = Client::start(paired(), pc.clone()).await;
    for request in [
        json!({"action":"pull","token":"wrong","kind":"text"}),
        json!({"action":"push","token":"wrong","item":{"kind":"text","size":1}}),
        json!({"action":"pair","token":token(),"invite":"test-invitation"}),
        json!({"action":"watch","token":token()}),
        json!({"action":"get","token":token()}),
        json!({"action":"put","token":token(),"item":{"kind":"text","size":1}}),
    ] {
        assert_eq!(
            read(&mut client.request(request).await).await["status"],
            "denied"
        );
    }
    for item in [
        json!({"kind":"file","name":"x","size":1}),
        json!({"kind":"png","size":16777217}),
        json!({"kind":"text","name":"x","size":1}),
    ] {
        let request = json!({"action":"push","token":token(),"item":item});
        assert_eq!(
            read(&mut client.request(request).await).await["status"],
            "invalid"
        );
    }
    let mut upload = client.request(push.clone()).await;
    assert_eq!(read(&mut upload).await["status"], "ready");
    upload.write_all(b"hello").await.unwrap();
    assert_eq!(read(&mut upload).await["status"], "ok");
    for kind in ["png", "file"] {
        let request = json!({"action":"pull","token":token(),"kind":kind});
        assert_eq!(
            read(&mut client.request(request).await).await["status"],
            "empty"
        );
    }
    let mut download = client.request(pull.clone()).await;
    assert_eq!(read(&mut download).await["item"]["size"], 5);
    let mut bytes = [0; 5];
    download.read_exact(&mut bytes).await.unwrap();
    assert_eq!(&bytes, b"hello");
    let mut image = client
        .request(json!({"action":"push","token":token(),"item":{"kind":"png","size":3}}))
        .await;
    assert_eq!(read(&mut image).await["status"], "ready");
    image.write_all(b"png").await.unwrap();
    assert_eq!(read(&mut image).await["status"], "ok");
    assert_eq!(&*pc.copied.lock().unwrap(), b"png");
    let mut pending = client.request(push).await;
    assert_eq!(read(&mut pending).await["status"], "ready");
    pc.locked.store(true, std::sync::atomic::Ordering::SeqCst);
    pending.write_all(b"other").await.unwrap();
    assert!(pending.read_u32().await.is_err());
    assert_eq!(&*pc.copied.lock().unwrap(), b"png");
    assert_eq!(
        read(&mut client.request(pull).await).await["status"],
        "empty"
    );
}
