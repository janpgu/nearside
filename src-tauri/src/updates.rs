use crate::{Controller, recording::Recordings};
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_updater::{Update, UpdaterExt};

const FEED: Option<&str> = option_env!("NEARSIDE_UPDATE_URL");
const KEY: Option<&str> = option_env!("NEARSIDE_UPDATE_PUBKEY");
const CONFIG_ERROR: &str = "This build has no valid update feed.";

pub fn configured() -> bool {
    cfg!(feature = "bundled-receiver")
        && FEED.is_some_and(|url| url.starts_with("https://"))
        && KEY.is_some_and(|key| !key.trim().is_empty())
}

async fn latest(app: &AppHandle) -> Result<Option<Update>, &'static str> {
    if !configured() {
        return Err(CONFIG_ERROR);
    }
    let url = FEED
        .ok_or(CONFIG_ERROR)?
        .parse()
        .map_err(|_| CONFIG_ERROR)?;
    let updater = app
        .updater_builder()
        .pubkey(KEY.ok_or(CONFIG_ERROR)?.trim())
        .endpoints(vec![url])
        .map_err(|_| CONFIG_ERROR)?
        .configure_client(|client| client.https_only(true).timeout(Duration::from_secs(90)))
        .build()
        .map_err(|_| CONFIG_ERROR)?;
    updater
        .check()
        .await
        .map_err(|_| "Could not check for updates. Try again later.")
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<String>, &'static str> {
    Ok(latest(&app).await?.map(|update| update.version))
}

#[tauri::command]
pub async fn install_update(
    app: AppHandle,
    version: String,
    controller: State<'_, Controller>,
    recordings: State<'_, Recordings>,
) -> Result<(), &'static str> {
    let status = controller.status();
    if !controller.focused() || !recordings.idle() || status.stream.is_some() || status.recovering {
        return Err("Return to the idle Nearside window first.");
    }
    // Never accept a download URL, installer bytes or a signature from the WebView.
    let update = latest(&app)
        .await?
        .filter(|update| update.version == version && update.download_url.scheme() == "https")
        .ok_or("Release changed. Check for updates again.")?;
    let bytes = update
        .download(|_, _| {}, || {})
        .await
        .map_err(|_| "Update download or signature verification failed.")?;
    let _idle = controller.reserve_idle()?;
    if !recordings.idle() {
        return Err("Finish recording first.");
    }
    update
        .install(bytes)
        .map_err(|_| "Could not start the verified installer.")
}
