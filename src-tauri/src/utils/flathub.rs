use crate::config::HTTP_CLIENT;
use crate::error::{AppError, Result};
use crate::utils::updater_utils::UpdateInfo;
use log::info;
use semver::Version;
use serde::Deserialize;
use std::time::Duration;
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

const APP_ID: &str = "gg.norisk.NoRiskClientLauncherV3";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Deserialize)]
pub struct Listing {
    releases: Vec<Release>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
}

pub fn newer_release(listing: &Listing, current: &Version) -> Option<UpdateInfo> {
    let latest = Version::parse(&listing.releases.first()?.version.replace('~', "-")).ok()?;
    (latest > *current).then(|| UpdateInfo {
        version: latest.to_string(),
        date: None,
        body: None,
        from_store: true,
    })
}

pub fn is_stable_branch(flatpak_info: &str) -> bool {
    flatpak_info.lines().any(|line| line.trim() == "branch=stable")
}

pub async fn find_update(current: &Version) -> Result<Option<UpdateInfo>> {
    let flatpak_info = tokio::fs::read_to_string("/.flatpak-info").await.unwrap_or_default();
    if !is_stable_branch(&flatpak_info) {
        info!("[Flathub] Update check skipped: only the stable branch is listed there");
        return Ok(None);
    }
    let listing: Listing = HTTP_CLIENT
        .get(format!("https://flathub.org/api/v2/appstream/{APP_ID}"))
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .and_then(|response| response.error_for_status())
        .map_err(|e| AppError::Other(format!("Flathub request failed: {e}")))?
        .json()
        .await
        .map_err(|e| AppError::Other(format!("Flathub answer is unreadable: {e}")))?;
    let update = newer_release(&listing, current);
    info!("[Flathub] Newer version: {:?}", update.as_ref().map(|u| &u.version));
    Ok(update)
}

pub async fn open_store_page(app: &AppHandle) -> Result<()> {
    let url = if software_center_available().await {
        format!("appstream://{APP_ID}")
    } else {
        format!("https://flathub.org/apps/{APP_ID}")
    };
    info!("[Flathub] Opening {url}");
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| AppError::Other(format!("Could not open the software center: {e}")))
}

#[cfg(target_os = "linux")]
async fn software_center_available() -> bool {
    let supported = async {
        let connection = zbus::Connection::session().await?;
        let options: std::collections::HashMap<&str, zbus::zvariant::Value> = Default::default();
        connection
            .call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.portal.OpenURI"),
                "SchemeSupported",
                &("appstream", options),
            )
            .await?
            .body()
            .deserialize::<bool>()
    };
    supported.await.unwrap_or(false)
}

#[cfg(not(target_os = "linux"))]
async fn software_center_available() -> bool {
    false
}
