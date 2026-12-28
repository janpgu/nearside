use nearside::capture::Close;
use std::time::Instant;
use tauri::{State, WebviewWindow, ipc::Channel};
use windows::{Win32::UI::WindowsAndMessaging::*, core::w};

pub type Recordings = nearside::capture::Recordings<Channel<()>>;

pub fn allow_close(recorder: &Recordings, window: &tauri::Window) -> bool {
    match recorder.request_close(Instant::now()) {
        Close::Exit => return true,
        Close::Wait => return false,
        Close::Stop(stop) if stop.send(()).is_ok() => return false,
        Close::Stop(_) | Close::Confirm => {}
    }
    // Never discard the tail automatically, even if the WebView hangs.
    // SAFETY: The strings are static and null-terminated. The handle is either
    // absent or belongs to `window`, which stays open while this handler for its
    // close request runs on its own thread.
    unsafe {
        MessageBoxW(
            window.hwnd().ok(),
            w!("The recording hasn't finished saving. Exit anyway? The video may be incomplete."),
            w!("Nearside"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}

#[tauri::command]
pub async fn recording_chunk(
    recorder: State<'_, Recordings>,
    request: tauri::ipc::Request<'_>,
) -> Result<(), &'static str> {
    let id = request
        .headers()
        .get("x-nearside-recording")
        .and_then(|v| v.to_str().ok())
        .ok_or("Missing recording ID.")?;
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err("Missing recording data.");
    };
    recorder.append(id, data)
}

#[tauri::command]
pub async fn finish_recording(
    window: WebviewWindow,
    recorder: State<'_, Recordings>,
    id: String,
    failed: bool,
    sound: State<'_, crate::loopback::Audio>,
) -> Result<Option<String>, &'static str> {
    sound.stop(&id);
    let (file, exit) = recorder.finish(&id, failed)?;
    if exit {
        window
            .close()
            .map_err(|_| "Recording ended. Close Nearside again.")?;
    }
    Ok(file)
}
