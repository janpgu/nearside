use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\Nearside";

fn enabled(name: &str, default: bool) -> bool {
    CURRENT_USER
        .open(KEY)
        .and_then(|key| key.get_u32(name))
        .unwrap_or(u32::from(default))
        != 0
}

fn save(name: &str, enabled: bool) -> Result<(), &'static str> {
    CURRENT_USER
        .create(KEY)
        .and_then(|key| key.set_u32(name, u32::from(enabled)))
        .map_err(|_| "Could not save this preference.")
}

#[tauri::command]
pub fn recovery_enabled() -> bool {
    enabled("AutoRecover", true)
}
#[tauri::command]
pub fn set_recovery(enabled: bool) -> Result<(), &'static str> {
    save("AutoRecover", enabled)
}

#[tauri::command]
pub fn notifications_enabled() -> bool {
    enabled("Notifications", false)
}
#[tauri::command]
pub fn set_notifications(enabled: bool) -> Result<(), &'static str> {
    save("Notifications", enabled)
}
