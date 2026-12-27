use nearside::capture::Recorder;
use std::{
    path::PathBuf,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{State, WebviewWindow, ipc::Channel};
use windows::{Win32::UI::WindowsAndMessaging::*, core::w};

#[derive(Default)]
pub struct Recordings {
    // CloseRequested runs on the window thread. Never wait for disk I/O there.
    state: Mutex<Lifecycle>,
    file: Mutex<Recorder>,
}

#[derive(Default)]
enum Lifecycle {
    #[default]
    Idle,
    Active {
        id: String,
        stop: Channel<()>,
        closing: Option<Instant>,
    },
    Exiting,
}

enum Close {
    Exit,
    Stop(Channel<()>),
    Wait,
    Confirm,
}

impl Recordings {
    pub fn begin(&self, dir: PathBuf, stop: Channel<()>) -> Result<String, &'static str> {
        let mut state = self.state.lock().unwrap();
        if !matches!(*state, Lifecycle::Idle) {
            return Err("Finish the current recording first.");
        }
        let id = self
            .file
            .lock()
            .map_err(|_| "Recorder unavailable.")?
            .begin(dir)?;
        *state = Lifecycle::Active {
            id: id.clone(),
            stop,
            closing: None,
        };
        Ok(id)
    }

    fn request_close(&self, now: Instant) -> Close {
        let mut state = self.state.lock().unwrap();
        match &mut *state {
            Lifecycle::Idle | Lifecycle::Exiting => {
                *state = Lifecycle::Exiting;
                Close::Exit
            }
            Lifecycle::Active { closing, stop, .. } => match closing {
                None => {
                    *closing = Some(now);
                    Close::Stop(stop.clone())
                }
                Some(since) if now.duration_since(*since) >= Duration::from_secs(10) => {
                    Close::Confirm
                }
                Some(_) => Close::Wait,
            },
        }
    }

    pub fn allow_close(&self, window: &tauri::Window) -> bool {
        match self.request_close(Instant::now()) {
            Close::Exit => return true,
            Close::Wait => return false,
            Close::Stop(stop) if stop.send(()).is_ok() => return false,
            Close::Stop(_) | Close::Confirm => {}
        }
        // Never discard the tail automatically, even if the WebView hangs.
        unsafe {
            MessageBoxW(
                window.hwnd().ok(),
                w!(
                    "The recording hasn't finished saving. Exit anyway? The video may be incomplete."
                ),
                w!("Nearside"),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            ) == IDYES
        }
    }

    fn finish(&self, id: &str, failed: bool) -> (Result<Option<String>, &'static str>, bool) {
        let result = self
            .file
            .lock()
            .map_err(|_| "Recorder unavailable.")
            .and_then(|mut file| file.finish(id));
        let mut state = self.state.lock().unwrap();
        let Lifecycle::Active {
            id: current,
            closing,
            ..
        } = &*state
        else {
            return (result, false);
        };
        if current != id {
            return (result, false);
        }
        let exit = closing.is_some() && !failed && result.is_ok();
        *state = if exit {
            Lifecycle::Exiting
        } else {
            Lifecycle::Idle
        };
        (result, exit)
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
    recorder
        .file
        .lock()
        .map_err(|_| "Recorder unavailable.")?
        .append(id, data)
}

#[tauri::command]
pub async fn finish_recording(
    window: WebviewWindow,
    recorder: State<'_, Recordings>,
    id: String,
    failed: bool,
) -> Result<Option<String>, &'static str> {
    let (result, exit) = recorder.finish(&id, failed);
    if exit {
        window
            .close()
            .map_err(|_| "Recording ended. Close Nearside again.")?;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel() -> Channel<()> {
        Channel::new(|_| Ok(()))
    }

    #[test]
    fn close_is_idempotent_and_does_not_block_on_the_file_lock() {
        let recordings = Recordings::default();
        let id = recordings.begin(std::env::temp_dir(), channel()).unwrap();
        let now = Instant::now();
        let file = recordings.file.lock().unwrap();
        assert!(matches!(recordings.request_close(now), Close::Stop(_)));
        assert!(matches!(recordings.request_close(now), Close::Wait));
        assert!(matches!(
            recordings.request_close(now + Duration::from_secs(10)),
            Close::Confirm
        ));
        drop(file);
        assert!(matches!(recordings.finish("stale", false), (Err(_), false)));
        assert!(matches!(recordings.request_close(now), Close::Wait));
        assert_eq!(recordings.finish(&id, false), (Ok(None), true));
        assert!(matches!(recordings.request_close(now), Close::Exit));
        assert!(recordings.begin(std::env::temp_dir(), channel()).is_err());
    }

    #[test]
    fn failed_save_keeps_the_window_open_for_the_error() {
        let recordings = Recordings::default();
        let id = recordings.begin(std::env::temp_dir(), channel()).unwrap();
        assert!(matches!(
            recordings.request_close(Instant::now()),
            Close::Stop(_)
        ));
        assert!(!recordings.finish(&id, true).1);
        let next = recordings.begin(std::env::temp_dir(), channel()).unwrap();
        assert_eq!(recordings.finish(&next, false), (Ok(None), false));
        assert!(matches!(
            recordings.request_close(Instant::now()),
            Close::Exit
        ));
    }
}
