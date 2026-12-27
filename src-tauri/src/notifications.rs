use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{HSTRING, Result},
};

// Only fixed, application-owned messages enter the notification history.
fn show(message: &'static str) -> Result<()> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(format!(r#"<toast duration="short"><visual><binding template="ToastGeneric"><text>{message}</text></binding></visual><audio silent="true"/></toast>"#)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&HSTRING::from("mirror"))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("app.nearside.desktop"))?
        .Show(&toast)
}

pub fn notify(message: &'static str) {
    // Shell policy or Do Not Disturb can suppress delivery. Keep shell calls
    // and registry access off the Bluetooth worker.
    tauri::async_runtime::spawn_blocking(move || {
        if crate::preferences::notifications_enabled()
            && unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok()
        {
            if show(message).is_err() {
                eprintln!("Windows notification unavailable.");
            }
            unsafe { RoUninitialize() };
        }
    });
}
