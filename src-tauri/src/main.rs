#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod bluetooth;
#[cfg(windows)]
mod controller;
#[cfg(windows)]
mod diagnostics;
#[cfg(any(windows, test))]
mod keyboard;
#[cfg(windows)]
mod launcher;
#[cfg(windows)]
mod loopback;
#[cfg(windows)]
mod notifications;
#[cfg(windows)]
mod pipe;
#[cfg(windows)]
mod preferences;
#[cfg(windows)]
mod receiver;
#[cfg(windows)]
mod recording;
#[cfg(windows)]
mod transfers;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod window_size;

#[cfg(windows)]
use controller::{Controller, Status};
#[cfg(windows)]
use nearside::control::Request;
#[cfg(windows)]
use tauri::{Manager, State, WebviewWindow, WindowEvent};

#[cfg(windows)]
#[tauri::command]
fn status(controller: State<'_, Controller>) -> DesktopStatus {
    DesktopStatus {
        updates: updates::configured(),
        phone: controller.status(),
        agent: controller.agent.status(),
        click_through: controller
            .click_through
            .load(std::sync::atomic::Ordering::Acquire),
    }
}

#[cfg(windows)]
#[derive(serde::Serialize)]
struct DesktopStatus {
    updates: bool,
    #[serde(rename = "clickThrough")]
    click_through: bool,
    #[serde(flatten)]
    phone: Status,
    agent: Option<nearside::agent_session::Status>,
}

#[cfg(windows)]
#[tauri::command]
fn request(controller: State<'_, Controller>, request: Request) -> Result<(), String> {
    controller.dispatch(request)
}

#[cfg(windows)]
#[tauri::command]
async fn size_window(
    window: WebviewWindow,
    controller: State<'_, Controller>,
    stream: Option<u64>,
    frame: Option<nearside::sizing::Frame>,
    reset: bool,
) -> Result<(), String> {
    if frame.is_some_and(|f| !f.valid()) || frame.is_some() != stream.is_some() {
        return Err("Invalid mirror dimensions.".into());
    }
    if frame.is_none() && window.is_fullscreen().map_err(|e| e.to_string())? {
        window.set_fullscreen(false).map_err(|e| e.to_string())?;
    }
    let picture = if let Some((id, frame)) = stream.zip(frame) {
        let Some(device) = controller.display_key(id) else {
            return Ok(());
        };
        Some((frame, device))
    } else {
        None
    };
    let (send, mut recv) = tauri::async_runtime::channel(1);
    let handle = window.hwnd().map_err(|e| e.to_string())?.0 as isize;
    window
        .run_on_main_thread(move || {
            let _ = send.try_send(window_size::update(
                windows::Win32::Foundation::HWND(handle as *mut _),
                picture,
                reset,
            ));
        })
        .map_err(|e| e.to_string())?;
    recv.recv().await.ok_or("Window was closed.")?
}

#[cfg(windows)]
#[tauri::command]
async fn frame(
    stream: u64,
    controller: State<'_, Controller>,
) -> Result<tauri::ipc::Response, String> {
    let Some(video) = controller.stream(stream) else {
        return Ok(tauri::ipc::Response::new(Vec::new()));
    };
    // A broken pipe is already terminal in Video. The worker decides whether
    // to restart it. A late decoder error must not cancel a replacement stream.
    tauri::async_runtime::spawn_blocking(move || match video.next_frame() {
        Err(_) if video.ended() => Ok(Vec::new()),
        result => result,
    })
    .await
    .map_err(|_| "Video worker stopped.")?
    .map(tauri::ipc::Response::new)
    .map_err(|_| "Receiver video ended unexpectedly.".into())
}

#[cfg(windows)]
#[tauri::command]
fn click_through(window: WebviewWindow, controller: State<'_, Controller>) -> Result<(), String> {
    if controller.live_stream().is_none()
        || window.app_handle().tray_by_id("nearside").is_none()
        || controller.agent.status().is_some()
    {
        return Err("Click-through needs the tray icon, a live mirror and no MCP session.".into());
    }
    controller.dispatch(Request::Disable)?;
    window
        .set_ignore_cursor_events(true)
        .map_err(|e| e.to_string())?;
    controller
        .click_through
        .store(true, std::sync::atomic::Ordering::Release);
    Ok(())
}

#[cfg(windows)]
#[tauri::command]
async fn mirror_window(
    window: WebviewWindow,
    controller: State<'_, Controller>,
    compact: bool,
    pinned: bool,
    fullscreen: Option<bool>,
) -> Result<(), String> {
    let full = fullscreen.unwrap_or(false);
    if full && (!compact || pinned) {
        return Err("Invalid full screen configuration.".into());
    }
    if (compact || pinned) && controller.live_stream().is_none() {
        return Err("Connect your iPhone first.".into());
    }
    tray::restore_mouse(&window).map_err(|e| e.to_string())?;
    let was_full = window.is_fullscreen().map_err(|e| e.to_string())?;
    if was_full && !full {
        window.set_fullscreen(false).map_err(|e| e.to_string())?;
    }
    let decorated = window.is_decorated().map_err(|e| e.to_string())?;
    if decorated == compact {
        window
            .set_decorations(!compact)
            .map_err(|e| e.to_string())?;
    }
    if let Err(e) = window.set_always_on_top(pinned).and_then(|_| {
        if full && !was_full {
            window.set_fullscreen(true)
        } else {
            Ok(())
        }
    }) {
        if decorated == compact {
            window
                .set_decorations(decorated)
                .map_err(|e| e.to_string())?;
        }
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(windows)]
#[tauri::command]
async fn drag_mirror(window: WebviewWindow) -> Result<(), String> {
    window.start_dragging().map_err(|e| e.to_string())
}

#[cfg(windows)]
#[tauri::command]
async fn screenshot(
    app: tauri::AppHandle,
    controller: State<'_, Controller>,
    request: tauri::ipc::Request<'_>,
) -> Result<String, &'static str> {
    let stream = request
        .headers()
        .get("x-nearside-stream")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .ok_or("Missing video source.")?;
    if controller.live_stream() != Some(stream) {
        return Err("The mirror disconnected.");
    }
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err("Missing frame.");
    };
    let dir = app
        .path()
        .picture_dir()
        .map_err(|_| "Cannot find Pictures.")?
        .join("Nearside");
    nearside::capture::screenshot(&dir, bytes)
}

#[cfg(windows)]
#[tauri::command]
fn start_recording(
    app: tauri::AppHandle,
    controller: State<'_, Controller>,
    recorder: State<'_, recording::Recordings>,
    stop: tauri::ipc::Channel<()>,
    audio: Option<bool>,
    sound: State<'_, loopback::Audio>,
    stream: u64,
) -> Result<String, &'static str> {
    if controller.live_stream() != Some(stream) {
        return Err("Connect a live mirror first.");
    }
    let dir = app
        .path()
        .video_dir()
        .map_err(|_| "Cannot find Videos.")?
        .join("Nearside");
    let pid = if audio.unwrap_or(false) {
        Some(
            controller
                .audio_source(stream)
                .ok_or("Mirror audio unavailable.")?,
        )
    } else {
        None
    };
    let id = recorder.begin(dir, stop)?;
    if let Some(pid) = pid {
        sound.start(id.clone(), stream, pid);
    }
    Ok(id)
}

#[cfg(all(test, windows, feature = "custom-protocol"))]
mod windows_tests;

#[cfg(windows)]
fn desktop() -> tauri::Builder<tauri::Wry> {
    tauri::Builder::default()
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("Missing main window")?;
            app.manage(Controller::start(window.hwnd()?));
            let handle = app.handle().clone();
            window_size::install(window.hwnd()?, move |resumed| {
                handle.state::<Controller>().power_changed(resumed)
            })?;
            app.manage(recording::Recordings::default());
            app.manage(transfers::Transfers::start(&window));
            app.manage(loopback::Audio::default());
            let tray_ready = !cfg!(test) && tray::install(app).is_ok();
            if tray_ready && preferences::standby_enabled() {
                app.state::<Controller>().dispatch(Request::Standby(true))?;
            }
            if !tray_ready
                || std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--tray"))
            {
                window.show()?;
            }
            Ok(())
        })
        .on_page_load(|webview, _| {
            if let Some(transfers) = webview.try_state::<transfers::Transfers>() {
                transfers.close();
            }
        })
        .on_window_event(|window, event| {
            if let Some(transfers) = window.try_state::<transfers::Transfers>() {
                match event {
                    WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                        transfers.close()
                    }
                    WindowEvent::Resized(_) if window.is_minimized().unwrap_or(true) => {
                        transfers.close()
                    }
                    WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
                        transfers.drop_files(paths)
                    }
                    _ => {}
                }
            }
            if let Some(controller) = window.try_state::<Controller>() {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        controller.revoke();
                        if recording::allow_close(&window.state::<recording::Recordings>(), window)
                        {
                            controller.shutdown();
                        } else {
                            api.prevent_close();
                            let _ = controller.dispatch(Request::Disable);
                        }
                    }
                    WindowEvent::Resized(_)
                        if window.is_minimized().unwrap_or(false)
                            && window.app_handle().tray_by_id("nearside").is_some() =>
                    {
                        controller.agent.stop();
                        controller.pause();
                        if window.state::<recording::Recordings>().idle() {
                            let _ = window.hide();
                        }
                    }
                    WindowEvent::Focused(false) => controller.blur(),
                    WindowEvent::Resized(_) => controller.pause(),
                    _ => {}
                }
            }
        })
}

#[cfg(windows)]
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--mcp")) {
        if pipe::stdio().is_err() {
            std::process::exit(1);
        }
        return;
    }
    desktop()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = tray::restore(app);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            diagnostics::check_connection,
            keyboard::windows::keyboard_layouts,
            transfers::transfer_action,
            transfers::transfer_status,
            transfers::transfer_setup,
            preferences::set_notifications,
            preferences::notifications_enabled,
            preferences::set_standby,
            preferences::standby_enabled,
            preferences::set_recovery,
            preferences::recovery_enabled,
            updates::check_update,
            updates::install_update,
            status,
            request,
            frame,
            size_window,
            mirror_window,
            click_through,
            drag_mirror,
            screenshot,
            audio::audio_outputs,
            audio::choose_output,
            agent::start_agent,
            agent::approve_agent,
            agent::stop_agent,
            agent::agent_frame,
            start_recording,
            loopback::audio_chunk,
            recording::recording_chunk,
            recording::finish_recording
        ])
        .run(tauri::generate_context!())
        .expect("Nearside could not start");
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Nearside requires Windows 11 and WebView2.");
}
