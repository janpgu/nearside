use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\Nearside";

pub fn auto_recover() -> bool {
    CURRENT_USER
        .open(KEY)
        .and_then(|key| key.get_u32("AutoRecover"))
        .unwrap_or(1)
        != 0
}

#[tauri::command]
pub fn set_recovery(enabled: bool) -> Result<(), &'static str> {
    CURRENT_USER
        .create(KEY)
        .and_then(|key| key.set_u32("AutoRecover", u32::from(enabled)))
        .map_err(|_| "Could not save your reconnection preference.")
}
#[tauri::command]
pub fn recovery_enabled() -> bool {
    auto_recover()
}
