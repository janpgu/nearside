use crate::{Controller, Request};
use tauri::{
    AppHandle, Manager,
    menu::{CheckMenuItem, MenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use windows_registry::CURRENT_USER;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn startup_command(path: &std::path::Path) -> Option<String> {
    Some(format!(r#""{}" --tray"#, path.to_str()?))
}

pub fn restore_mouse(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use std::sync::atomic::Ordering;
    let controller = window.state::<Controller>();
    if controller.click_through.load(Ordering::Acquire) {
        window.set_ignore_cursor_events(false)?;
        controller.click_through.store(false, Ordering::Release);
    }
    Ok(())
}

pub fn restore(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        restore_mouse(&window)?;
        window.show()?;
        window.unminimize()?;
        window.set_focus()?;
    }
    Ok(())
}

pub fn install(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let command = startup_command(&std::env::current_exe()?).ok_or("Unsupported app path")?;
    let enabled = CURRENT_USER
        .open(RUN)
        .and_then(|key| key.get_string("Nearside"))
        .is_ok_and(|saved| saved == command);
    let startup = CheckMenuItem::with_id(
        app,
        "startup",
        "Launch at sign-in",
        true,
        enabled,
        None::<&str>,
    )?;
    let menu = MenuBuilder::new(app)
        .text("open", "Open Nearside")
        .text("connect", "Connect iPhone")
        .text("stop", "Stop receiver")
        .separator()
        .item(&startup)
        .separator()
        .text("quit", "Quit")
        .build()?;
    TrayIconBuilder::with_id("nearside")
        .icon(app.default_window_icon().ok_or("Missing app icon")?.clone())
        .tooltip("Nearside")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                let _ = restore(tray.app_handle());
            }
        })
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => {
                let _ = restore(app);
            }
            "stop" => {
                if let Some(controller) = app.try_state::<Controller>() {
                    let _ = controller.dispatch(Request::StopReceiver);
                }
            }
            "connect" => {
                if restore(app).is_ok()
                    && let Some(controller) = app.try_state::<Controller>()
                    && controller.status().stream.is_none()
                    && !controller.status().recovering
                {
                    let _ = controller.dispatch(Request::StartReceiver);
                }
            }
            "startup" => {
                if let Ok(on) = startup.is_checked()
                    && CURRENT_USER
                        .create(RUN)
                        .and_then(|key| {
                            if on {
                                key.set_string("Nearside", &command)
                            } else {
                                key.remove_value("Nearside")
                            }
                        })
                        .is_err()
                {
                    let _ = startup.set_checked(!on);
                    use windows::{Win32::UI::WindowsAndMessaging::*, core::w};
                    // SAFETY: Both strings are static, null-terminated UTF-16. There is no owner.
                    unsafe {
                        MessageBoxW(
                            None,
                            w!("Windows could not change launch at sign-in."),
                            w!("Nearside"),
                            MB_ICONWARNING,
                        );
                    }
                }
            }
            "quit" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = restore(app);
                    let _ = window.close();
                }
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

#[test]
fn startup_quotes_the_executable_and_only_starts_the_tray() {
    assert_eq!(
        startup_command(std::path::Path::new(r"C:\My Apps\Nearside.exe")).unwrap(),
        r#""C:\My Apps\Nearside.exe" --tray"#
    );
}
