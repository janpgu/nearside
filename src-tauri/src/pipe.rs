//! Local transport between the two modes of the same installed executable.
use nearside::{automation::Call, mcp};
use serde_json::Value;
use std::{io, os::windows::io::AsRawHandle, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
    time::timeout,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::{
            Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
            Threading::{
                GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::PWSTR,
};

const NAME: &str = r"\\.\pipe\Nearside.MCP.v1";
const MAX_CALL: usize = 32 * 1024;
const MAX_REPLY: usize = 12 * 1024 * 1024;

pub fn image(process: HANDLE) -> windows::core::Result<Vec<u16>> {
    let mut buffer = vec![0; 32768];
    let mut len = buffer.len() as u32;
    // SAFETY: len is the capacity of buffer in UTF-16 units and both outlive the call.
    // Windows validates the process handle and never writes past len.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )?
    };
    buffer.truncate(len as usize);
    Ok(buffer)
}

fn verify(pipe: &impl AsRawHandle, server: bool) -> io::Result<u32> {
    let handle = HANDLE(pipe.as_raw_handle());
    let mut pid = 0;
    // SAFETY: pipe is borrowed, so its handle stays open. pid is a live u32. peer is owned
    // here and closed exactly once. GetCurrentProcess is a pseudo handle that needs no close.
    unsafe {
        if server {
            GetNamedPipeClientProcessId(handle, &mut pid)
        } else {
            GetNamedPipeServerProcessId(handle, &mut pid)
        }
        .map_err(io::Error::other)?;
        let peer =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map_err(io::Error::other)?;
        let path = image(peer);
        CloseHandle(peer).map_err(io::Error::other)?;
        if path.map_err(io::Error::other)?
            != image(GetCurrentProcess()).map_err(io::Error::other)?
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    Ok(pid)
}

pub fn listen() -> io::Result<NamedPipeServer> {
    create(NAME)
}

fn create(name: &str) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(true)
        .max_instances(1)
        .reject_remote_clients(true)
        .create(name)
}

async fn accept(pipe: &NamedPipeServer) -> io::Result<u32> {
    pipe.connect().await?;
    verify(pipe, true)
}

async fn send(
    pipe: &mut (impl AsyncWrite + Unpin),
    value: &impl serde::Serialize,
    limit: usize,
) -> io::Result<()> {
    let bytes = serde_json::to_vec(value)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    pipe.write_u32(bytes.len() as u32).await?;
    pipe.write_all(&bytes).await
}

async fn read<T: serde::de::DeserializeOwned>(
    pipe: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> io::Result<T> {
    let len = pipe.read_u32().await? as usize;
    if len > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = vec![0; len];
    pipe.read_exact(&mut bytes).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub async fn serve<F, Fut>(
    pipe: &mut NamedPipeServer,
    connected: impl FnOnce(u32),
    call: F,
) -> io::Result<()>
where
    F: Fn(Call) -> Fut,
    Fut: std::future::Future<Output = Value>,
{
    connected(accept(pipe).await?);
    loop {
        let request = read(pipe, MAX_CALL).await?;
        // This bridge is serial. Drop pending work on EOF or unexpected pipelining.
        let result = tokio::select! {
            biased;
            _=pipe.read_u8()=>return Ok(()),
            result=timeout(Duration::from_secs(12),call(request))=>result?,
        };
        timeout(Duration::from_secs(5), send(pipe, &result, MAX_REPLY)).await??;
    }
}

async fn exchange(client: &mut Option<NamedPipeClient>, call: &Call) -> io::Result<Value> {
    if client.is_none() {
        if !matches!(call, Call::GetStatus {}) {
            return Ok(mcp::text(
                "Use get_status to establish an approved Nearside session first.",
                true,
            ));
        }
        let pipe = ClientOptions::new().open(NAME)?;
        verify(&pipe, false)?;
        *client = Some(pipe);
    }
    let pipe = client.as_mut().unwrap();
    send(pipe, call, MAX_CALL).await?;
    read(pipe, MAX_REPLY).await
}

pub fn stdio() -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let mut client = None;
    mcp::serve(
        io::stdin().lock(),
        io::stdout().lock(),
        |call| match runtime.block_on(async {
            timeout(Duration::from_secs(19), async {
                let reconnect = client.is_some() && matches!(call, Call::GetStatus {});
                let result = exchange(&mut client, &call).await;
                // Only a status request may reconnect after the previous invitation ended.
                if reconnect && result.is_err() {
                    client = None;
                    return exchange(&mut client, &call).await;
                }
                result
            })
            .await
        }) {
            Ok(Ok(reply)) => reply,
            _ => {
                client = None;
                mcp::text(
                    "No active connection. Open Mirror tools → Start MCP, then call get_status. An interrupted action may have run. Do not retry it automatically.",
                    true,
                )
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn private_pipe_verifies_peers_and_returns_a_large_frame() {
        let name = format!("{NAME}.test.{}", std::process::id());
        let mut server = create(&name).unwrap();
        assert!(create(&name).is_err());
        let worker = tokio::spawn(async move {
            serve(
                &mut server,
                |_| {},
                |request| async move {
                    match request {
                        Call::GetStatus {} => json!({"view":true}),
                        Call::Screenshot {} => json!({"data":"a".repeat(512*1024)}),
                        _ => panic!(),
                    }
                },
            )
            .await
        });
        timeout(Duration::from_secs(5), async {
            let client = ClientOptions::new().open(&name).unwrap();
            verify(&client, false).unwrap();
            let mut connection = Some(client);
            let status = exchange(&mut connection, &Call::GetStatus {})
                .await
                .unwrap();
            assert_eq!(status["view"], true);
            let frame = exchange(&mut connection, &Call::Screenshot {})
                .await
                .unwrap();
            assert_eq!(frame["data"].as_str().unwrap().len(), 512 * 1024);
            drop(connection);
            assert!(worker.await.unwrap().is_err());
        })
        .await
        .unwrap();
    }
}
