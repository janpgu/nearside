//! A single SSH session for Shortcuts' Run Script Over SSH action. The script
//! field is a verb, never interpreted as a program or passed to the OS.
use super::MAX_WIRE;
use russh::{
    Channel, ChannelId, ChannelMsg, MethodKind,
    keys::{Algorithm, HashAlg, PrivateKey, PublicKey},
    server::{self, Auth, Msg, Session, VerifiedPublicKey},
};
use std::{sync::Arc, time::Duration};
use tokio::{net::TcpStream, sync::oneshot, time::timeout};

pub enum Transfer {
    Pair,
    Send { phone: String, data: String },
    Receive { phone: String },
}

#[derive(PartialEq)]
#[cfg_attr(test, derive(Debug))]
pub enum Reply {
    Candidate(String),
    Sent,
    Received(Vec<u8>),
}

pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

type Ready = (Channel<Msg>, String);

struct Endpoint {
    expected: Option<String>,
    verified: Option<String>,
    verb: &'static [u8],
    channel: Option<Channel<Msg>>,
    ready: Option<oneshot::Sender<Ready>>,
}

impl server::Handler for Endpoint {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let id = fingerprint(key.public_key);
        if user != "nearside"
            || key.public_key.algorithm() != Algorithm::Ed25519
            || self
                .expected
                .as_ref()
                .is_some_and(|expected| expected != &id)
        {
            return Ok(Auth::reject());
        }
        self.verified = Some(id);
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<(), Self::Error> {
        if self.verified.is_some() && self.ready.is_some() && self.channel.is_none() {
            self.channel = Some(channel);
            reply.accept().await;
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        id: ChannelId,
        request: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if request.trim_ascii() != self.verb || self.channel.as_ref().map(Channel::id) != Some(id) {
            session.channel_failure(id)?;
            return Err(russh::Error::Disconnect);
        }
        let (Some(channel), Some(key), Some(tx)) =
            (self.channel.take(), self.verified.take(), self.ready.take())
        else {
            return Err(russh::Error::Disconnect);
        };
        session.channel_success(id)?;
        tx.send((channel, key))
            .map_err(|_| russh::Error::Disconnect)
    }
}

const FAILED: &str = "Check the Shortcut name, SSH key, user and get/put command.";
const INCOMPLETE: &str = "Clipboard transfer interrupted. Retry with Nearside focused.";

async fn exchange(
    ready: oneshot::Receiver<Ready>,
    transfer: Transfer,
) -> Result<Reply, &'static str> {
    let (mut channel, phone) = ready.await.map_err(|_| FAILED)?;
    let result = match transfer {
        Transfer::Pair => {
            // Pairing can only send a fixed sample. Clipboard access requires a
            // separate, subsequent transfer after approval on the PC.
            channel
                .data_bytes("TmVhcnNpZGU=")
                .await
                .map_err(|_| INCOMPLETE)?;
            Reply::Candidate(phone)
        }
        Transfer::Send { data, .. } => {
            channel.data_bytes(data).await.map_err(|_| INCOMPLETE)?;
            Reply::Sent
        }
        Transfer::Receive { .. } => {
            let mut wire = Vec::new();
            loop {
                match channel.wait().await {
                    Some(ChannelMsg::Data { data }) => {
                        if wire.len() + data.len() > MAX_WIRE {
                            return Err(super::LARGE);
                        }
                        wire.extend_from_slice(&data);
                    }
                    Some(ChannelMsg::Eof) => break,
                    Some(ChannelMsg::Close) | None => return Err(INCOMPLETE),
                    _ => {}
                }
            }
            Reply::Received(wire)
        }
    };
    channel.eof().await.map_err(|_| INCOMPLETE)?;
    channel.exit_status(0).await.map_err(|_| INCOMPLETE)?;
    channel.close().await.map_err(|_| INCOMPLETE)?;
    Ok(result)
}

pub async fn serve(
    stream: TcpStream,
    host: PrivateKey,
    transfer: Transfer,
) -> Result<Reply, &'static str> {
    let (expected, verb): (_, &[u8]) = match &transfer {
        Transfer::Pair => (None, b"get"),
        Transfer::Send { phone, .. } => (Some(phone.clone()), b"get"),
        Transfer::Receive { phone } => (Some(phone.clone()), b"put"),
    };
    let mut config = server::Config::default();
    config.keys.push(host);
    config.methods = [MethodKind::PublicKey].as_slice().into();
    config.max_auth_attempts = 4;
    config.max_channels = 1;
    config.inactivity_timeout = Some(Duration::from_secs(12));
    let (tx, rx) = oneshot::channel();
    let handler = Endpoint {
        expected,
        verified: None,
        verb,
        channel: None,
        ready: Some(tx),
    };
    // Drive the session here so losing focus or timing out drops the socket,
    // including the SSH task. Never detach a server from its initiating action.
    let (_handle, session) = server::start_stream(Arc::new(config), stream, handler)
        .await
        .map_err(|_| FAILED)?;
    tokio::pin!(session);
    let response = tokio::select! {
        result = exchange(rx, transfer) => result?,
        _ = &mut session => return Err(FAILED),
    };
    // Allow the transport to flush the last channel packet and the peer to close.
    let _ = timeout(Duration::from_secs(1), session).await;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::{
        client,
        keys::{PrivateKeyWithHashAlg, PublicKeyOrCertificate},
    };
    use tokio::net::TcpListener;

    struct Phone(String);
    impl client::Handler for Phone {
        type Error = russh::Error;
        async fn check_server_key(
            &mut self,
            host: &PublicKeyOrCertificate,
        ) -> Result<bool, Self::Error> {
            Ok(fingerprint(&host.public_key()) == self.0)
        }
    }

    fn key() -> PrivateKey {
        PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap()
    }

    async fn attempt(
        request: Transfer,
        client_key: PrivateKey,
        command: &str,
        input: &[u8],
    ) -> (Result<Reply, &'static str>, Vec<u8>) {
        let host = key();
        let server_id = fingerprint(host.public_key());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = async {
            let (socket, _) = listener.accept().await.unwrap();
            serve(socket, host, request).await
        };
        let client = async {
            let mut session =
                client::connect(Arc::new(client::Config::default()), addr, Phone(server_id))
                    .await
                    .unwrap();
            let auth = session
                .authenticate_publickey(
                    "nearside",
                    PrivateKeyWithHashAlg::new(Arc::new(client_key), None),
                )
                .await;
            if !auth.is_ok_and(|auth| auth.success()) {
                return vec![];
            }
            let mut channel = session.channel_open_session().await.unwrap();
            channel.exec(true, command).await.unwrap();
            if !input.is_empty() {
                channel.data(input).await.unwrap();
            }
            channel.eof().await.unwrap();
            let mut data = vec![];
            while let Some(msg) = channel.wait().await {
                if let ChannelMsg::Data { data: chunk } = msg {
                    data.extend_from_slice(&chunk);
                }
            }
            data
        };
        timeout(Duration::from_secs(8), async {
            tokio::join!(server, client)
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn paired_ssh_round_trip_spans_multiple_channel_windows() {
        let client = key();
        let phone = fingerprint(client.public_key());
        let (reply, sample) = attempt(Transfer::Pair, client.clone(), "get", &[]).await;
        assert_eq!(reply, Ok(Reply::Candidate(phone.clone())));
        assert_eq!(sample, b"TmVhcnNpZGU=");
        let data = "abcd".repeat(800_000);
        let (reply, bytes) = attempt(
            Transfer::Send {
                phone: phone.clone(),
                data: data.clone(),
            },
            client.clone(),
            "get\n",
            &[],
        )
        .await;
        assert_eq!(reply, Ok(Reply::Sent));
        assert!(bytes == data.as_bytes());
        let (reply, _) = attempt(Transfer::Receive { phone }, client, "put", &bytes).await;
        assert!(reply == Ok(Reply::Received(bytes)));
    }

    #[tokio::test]
    async fn rejects_other_keys_wrong_direction_and_unknown_commands() {
        let client = key();
        let phone = fingerprint(client.public_key());
        for (identity, cmd) in [(key(), "get"), (client.clone(), "put"), (client, "other")] {
            let (result, data) = attempt(
                Transfer::Send {
                    phone: phone.clone(),
                    data: "test".into(),
                },
                identity,
                cmd,
                &[],
            )
            .await;
            assert!(result.is_err() && data.is_empty());
        }
    }
}
