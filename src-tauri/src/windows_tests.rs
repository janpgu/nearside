use super::{desktop, recording, request, status};
use std::{fs, path::PathBuf, sync::mpsc, time::Duration};
use tauri::{Manager, State, WebviewWindow, ipc::Channel, webview::PageLoadEvent};

// Only the test binary accepts a synthetic canvas. The production command
// requires a live sender and always chooses the user's Videos directory.
#[tauri::command]
fn start_recording(
    recorder: State<'_, recording::Recordings>,
    stop: Channel<()>,
    output: State<'_, PathBuf>,
) -> Result<String, &'static str> {
    recorder.begin(output.inner().clone(), stop)
}

#[tauri::command]
async fn close_test_window(window: WebviewWindow) -> Result<(), String> {
    eprintln!("Encoder started. Requesting close.");
    window.close().map_err(|e| e.to_string())
}

#[tauri::command]
fn fail_test(app: tauri::AppHandle, message: String) {
    eprintln!("WebView2 test failed: {message}");
    app.exit(1);
}

#[test]
#[ignore = "npm run test:windows prepares a temporary WebView2 profile and test script"]
fn record_and_close() {
    let dir =
        PathBuf::from(std::env::var_os("NEARSIDE_TEST_DIR").expect("Use npm run test:windows"));
    let script = fs::read_to_string(dir.join("webview.js")).unwrap();
    let app = desktop()
        .any_thread()
        .manage(dir.clone())
        .invoke_handler(tauri::generate_handler![
            status,
            request,
            self::start_recording,
            recording::recording_chunk,
            recording::finish_recording,
            close_test_window,
            fail_test
        ])
        .on_page_load(move |view, event| {
            if event.event() == PageLoadEvent::Finished {
                eprintln!("WebView2 loaded. Starting recording exercise.");
                if view.eval(&script).is_err() {
                    view.app_handle().exit(1);
                }
            }
        })
        .on_window_event(|_, event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                eprintln!("Native close requested");
            }
        })
        .build(tauri::generate_context!())
        .unwrap();

    let (done, shutdown) = mpsc::channel();
    let handle = app.handle().clone();
    std::thread::spawn(move || {
        if shutdown.recv_timeout(Duration::from_secs(30)).is_err() {
            eprintln!("Timed out waiting for the recorded window to close");
            handle.exit(2);
        }
    });
    let code = app.run_return(|_, _| {});
    let _ = done.send(());
    assert_eq!(code, 0);
    let clips: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "webm"))
        .collect();
    assert_eq!(clips.len(), 1);
    let bytes = fs::read(&clips[0]).unwrap();
    assert!(bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]));
    assert!(
        bytes.windows(4).any(|w| w == [0x1f, 0x43, 0xb6, 0x75]),
        "No WebM cluster"
    );
}
