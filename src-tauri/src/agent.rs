use crate::{controller::Controller, pipe};
use base64::{Engine, engine::general_purpose::STANDARD};
use nearside::{
    agent_session::{CLOSED, Grant},
    automation::{Call, Job},
    input::Mode,
    mcp::text,
};
use serde_json::{Value, json};
use std::time::Duration;
use tauri::{Manager, State};
use tokio::{sync::oneshot, time::sleep};

#[tauri::command]
pub async fn start_agent(
    app: tauri::AppHandle,
    controller: State<'_, Controller>,
    stream: u64,
) -> Result<(), &'static str> {
    if controller
        .click_through
        .load(std::sync::atomic::Ordering::Acquire)
        || !controller.focused()
        || controller.live_stream() != Some(stream)
    {
        return Err("Focus a live mirror first.");
    }
    let mut pipe = pipe::listen().map_err(|_| "MCP is busy. Close other sessions and retry.")?;
    let id = controller.agent.start(stream, controller.stamp().token)?;
    tauri::async_runtime::spawn(async move {
        let state = app.state::<Controller>();
        let c = state.inner();
        let server = pipe::serve(
            &mut pipe,
            |pid| c.agent.connected(id, crate::launcher::identify(pid)),
            |request| async move { run(c, id, request).await.unwrap_or_else(|e| text(e, true)) },
        );
        tokio::select! {
            _=server=>{},
            _=async {
                while c.agent.current(id,c.live_stream(),c.stamp().token) {
                    sleep(Duration::from_millis(100)).await;
                }
            }=>{},
        }
        c.agent.finish(id);
    });
    Ok(())
}

#[tauri::command]
pub fn approve_agent(
    controller: State<'_, Controller>,
    id: u64,
    code: String,
    control: bool,
    minutes: u16,
) -> Result<(), &'static str> {
    if !controller.focused() {
        return Err("Focus Nearside to approve.");
    }
    let token = controller.stamp().token;
    controller.agent.approve(
        id,
        &code,
        Grant { control, minutes },
        controller.live_stream(),
        token,
        controller.status().token == Some(token),
    )
}

#[tauri::command]
pub fn stop_agent(controller: State<'_, Controller>) {
    controller.agent.stop();
}

#[tauri::command]
pub fn agent_frame(controller: State<'_, Controller>, request: tauri::ipc::Request<'_>) {
    if let Some(id) = request
        .headers()
        .get("x-nearside-frame")
        .and_then(|v| v.to_str().ok()?.parse().ok())
        && let tauri::ipc::InvokeBody::Raw(bytes) = request.body()
        && bytes.len() <= 8 * 1024 * 1024
    {
        controller.agent.deliver(id, bytes);
    }
}

async fn run(c: &Controller, id: u64, call: Call) -> Result<Value, &'static str> {
    let stamp = c.stamp();
    if !c.agent.current(id, c.live_stream(), stamp.token) {
        return Err(CLOSED);
    }
    let Some(permit) = c.agent.permit(id) else {
        if !matches!(call, Call::GetStatus {}) {
            return Err("Awaiting approval. Call get_status for the code.");
        }
        let code = c.agent.identify(id)?;
        return Ok(text(
            &format!(
                "Ask the user to compare {code} in Nearside and choose View or Control. Wait for approval."
            ),
            false,
        ));
    };
    let status = c.status();
    let display = status.display.ok_or(CLOSED)?;
    let revision = display.revision;
    let control = permit.control && status.token == Some(stamp.token);
    let ready = control && !status.layout_pending && c.agent_window_ready();
    match call {
        Call::GetStatus {} => {
            let capabilities = json!({
                "width":display.width,"height":display.height,"revision":revision,
                "control":control,"inputReady":ready,"screenshot":true,
                "gestures":control && status.active_settings.is_some_and(|s|s.mode!=Mode::Pointer),
                "keyboard":control && status.available[3],"home":control && status.available[2],
            });
            Ok(text(&capabilities.to_string(), false))
        }
        Call::Screenshot {} => {
            c.agent.activity(id, &call);
            let frame = c
                .agent
                .capture(id, revision, display.width, display.height)?
                .await
                .map_err(|_| CLOSED)?;
            if !frame.starts_with(b"\xff\xd8") || !frame.ends_with(b"\xff\xd9") {
                return Err("Frame unavailable. Check the mirror.");
            }
            let encoded = STANDARD.encode(frame);
            if !permit.valid(c.live_stream(), c.stamp().token)
                || c.status().display.is_none_or(|d| d.revision != revision)
            {
                return Err("Mirror changed. Check status.");
            }
            Ok(
                json!({"content":[{"type":"text","text":format!("{} × {} px, revision {revision}",display.width,display.height)},{"type":"image","mimeType":"image/jpeg","data":encoded}]}),
            )
        }
        _ => {
            if !ready {
                return Err(
                    "Approve control, enable phone input and keep Nearside open without minimizing it.",
                );
            }
            c.agent.activity(id, &call);
            let (done, result) = oneshot::channel();
            c.automate(
                stamp,
                Job {
                    permit,
                    call,
                    revision,
                    done,
                },
            )?;
            result
                .await
                .map_err(|_| "Input cancelled. Check the phone.")??;
            Ok(text(
                "Sent over Bluetooth. Verify the result on screen.",
                false,
            ))
        }
    }
}
