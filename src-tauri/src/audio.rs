use nearside::runtime::audio_sink;
use std::process::Command;
use windows::Win32::{
    Devices::FunctionDiscovery::PKEY_Device_FriendlyName, Media::Audio::*, System::Com::*,
};
use windows_registry::CURRENT_USER;

const KEY: &str = r"Software\Nearside";
const UNAVAILABLE: &str =
    "Audio device unavailable. Choose a different audio output and reconnect.";

#[derive(serde::Serialize)]
pub struct Output {
    id: String,
    name: String,
}

fn outputs() -> windows::core::Result<Vec<Output>> {
    // SAFETY: Callers run on the window thread or the receiver worker, which
    // both have a COM apartment. GetId returns a null-terminated string that we
    // own, copy and then free exactly once with the COM allocator.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)?;
        let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut result = Vec::new();
        for index in 0..devices.GetCount()? {
            let device = devices.Item(index)?;
            let raw = device.GetId()?;
            let id = raw.to_string();
            CoTaskMemFree(Some(raw.0.cast()));
            let Ok(id) = id else { continue };
            if audio_sink(&id).is_none() {
                continue;
            }
            let name = device
                .OpenPropertyStore(STGM_READ)?
                .GetValue(&PKEY_Device_FriendlyName)?
                .to_string();
            result.push(Output { id, name });
        }
        Ok(result)
    }
}

fn selected() -> String {
    CURRENT_USER
        .open(KEY)
        .and_then(|k| k.get_string("Output"))
        .unwrap_or_default()
}

#[tauri::command]
pub fn audio_outputs() -> Result<(String, Vec<Output>), &'static str> {
    Ok((
        selected(),
        outputs().map_err(|_| "Windows could not list audio outputs.")?,
    ))
}

fn validate(id: &str) -> Result<(), &'static str> {
    if !id.is_empty()
        && !outputs()
            .map_err(|_| UNAVAILABLE)?
            .iter()
            .any(|d| d.id == id)
    {
        return Err(UNAVAILABLE);
    }
    Ok(())
}

#[tauri::command]
pub fn choose_output(id: String) -> Result<(), &'static str> {
    validate(&id)?;
    CURRENT_USER
        .create(KEY)
        .and_then(|k| k.set_string("Output", id))
        .map_err(|_| "Could not save your audio output.")
}

pub fn route(command: &mut Command) -> Result<(), &'static str> {
    let id = selected();
    if !id.is_empty() {
        validate(&id)?;
        command.args(["-as", &audio_sink(&id).ok_or(UNAVAILABLE)?]);
    }
    Ok(())
}
