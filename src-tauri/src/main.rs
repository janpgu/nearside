#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod bluetooth;
#[cfg(windows)]
mod controller;
#[cfg(windows)]
mod receiver;

#[cfg(windows)]
use controller::{Controller, Request, Status};
#[cfg(windows)]
use tauri::{Manager, State, WebviewWindow, WindowEvent};

#[cfg(windows)]
#[tauri::command]
fn status(controller: State<'_, Controller>) -> Status {
    controller.status()
}

#[cfg(windows)]
#[tauri::command]
fn request(controller: State<'_, Controller>, request: Request) -> Result<(), String> {
    controller.dispatch(request)
}

#[cfg(windows)]
#[tauri::command]
fn launch(window: WebviewWindow, controller: State<'_, Controller>) -> Result<(), String> {
    controller.revoke();
    if cfg!(feature = "bundled-receiver") {
        controller.dispatch(Request::StartReceiver)
    } else {
        receiver::launch_external(window.hwnd().map_err(|e| e.to_string())?)
    }
}

#[cfg(windows)]
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let window = app
                .get_webview_window("main")
                .ok_or("Missing main window")?;
            app.manage(Controller::start(window.hwnd()?));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let Some(controller) = window.try_state::<Controller>() {
                match event {
                    WindowEvent::CloseRequested { .. } => controller.shutdown(),
                    WindowEvent::Focused(false) => controller.pause(),
                    WindowEvent::Resized(_) => controller.revoke(),
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![status, request, launch])
        .run(tauri::generate_context!())
        .expect("Nearside could not start");
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Nearside requires Windows 11 and WebView2.");
}
