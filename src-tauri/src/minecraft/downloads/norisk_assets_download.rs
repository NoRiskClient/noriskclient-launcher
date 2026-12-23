use crate::error::{AppError, Result};
use crate::minecraft::auth::minecraft_auth::Credentials;
use crate::minecraft::downloads::norisk_asset_bucket::{ManifestRequest, NoriskAssetBucket};
use crate::minecraft::dto::norisk_meta::NoriskAssets;
use crate::minecraft::launch::launch_summary::DownloadStats;
use crate::state::event_state::{EventPayload, EventType};
use crate::state::profile_state::Profile;
use crate::state::State;
use log::{error, info, warn};
use std::path::Path;
use tokio::fs;
use uuid::Uuid;

const OVERRIDES_PREFIX: &str = "overrides/";

pub async fn install_asset_overrides(
    profile: &Profile,
    credentials: Option<&Credentials>,
    is_experimental: bool,
    concurrent_downloads: usize,
    stats: &DownloadStats,
) -> Result<()> {
    let state = State::get().await?;
    let game_directory = state
        .profile_manager
        .calculate_instance_path_for_profile(profile)?;

    let legacy_instance = game_directory.clone();
    tokio::spawn(async move {
        remove_legacy_asset_copy(&legacy_instance).await;
    });

    let Some(pack_id) = profile
        .effective_norisk_pack_id()
        .await
        .filter(|id| !id.is_empty())
    else {
        return Ok(());
    };
    let Some(credentials) = credentials else {
        warn!("[NRC Assets] No credentials, skipping overrides");
        return Ok(());
    };
    let Ok(request) = ManifestRequest::for_account(credentials, is_experimental) else {
        return Ok(());
    };

    let buckets = state
        .norisk_pack_manager
        .get_config()
        .await
        .get_resolved_pack_definition(&pack_id)?
        .assets;

    emit_progress(&state, profile.id, "Checking NoRiskClient overrides...", 0.0).await?;
    for bucket_id in buckets {
        let bucket = NoriskAssetBucket::new(&bucket_id);
        let installed = async {
            let mut assets = bucket.recent_manifest(&request).await?;
            assets.objects.retain(|name, _| name.starts_with(OVERRIDES_PREFIX));
            install_overrides(&bucket, &assets, &game_directory, concurrent_downloads, stats).await
        }
        .await;
        if let Err(e) = installed {
            error!("[NRC Assets '{}'] Could not install overrides: {}", bucket_id, e);
        }
    }
    emit_progress(&state, profile.id, "NoRiskClient overrides ready", 1.0).await
}

pub async fn install_overrides(
    bucket: &NoriskAssetBucket,
    overrides: &NoriskAssets,
    game_directory: &Path,
    concurrent_downloads: usize,
    stats: &DownloadStats,
) -> Result<()> {
    if overrides.objects.is_empty() {
        return Ok(());
    }
    let missing = bucket.missing(overrides).await;
    let report = bucket
        .download(missing, concurrent_downloads, Some(stats), || async { false })
        .await;

    for (name, asset) in &overrides.objects {
        let Some(relative_path) = name.strip_prefix(OVERRIDES_PREFIX) else {
            continue;
        };
        let target = game_directory.join(relative_path);
        let source = bucket.object_path(&asset.hash);
        if fs::try_exists(&target).await? || !fs::try_exists(&source).await? {
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).await?;
        }
        fs::copy(&source, &target).await?;
    }

    if report.is_complete() {
        Ok(())
    } else {
        Err(AppError::Download(format!("{} overrides failed to download", report.failed)))
    }
}

async fn emit_progress(state: &State, profile_id: Uuid, message: &str, progress: f64) -> Result<()> {
    state
        .emit_event(EventPayload {
            event_id: Uuid::new_v4(),
            event_type: EventType::DownloadingNoRiskClientAssets,
            target_id: Some(profile_id),
            message: message.to_string(),
            progress: Some(progress),
            error: None,
        })
        .await
}

pub async fn remove_legacy_asset_copy(instance: &Path) -> bool {
    let legacy = instance.join("NoRiskClient").join("assets");
    if !fs::try_exists(&legacy).await.unwrap_or(false) {
        return false;
    }
    match fs::remove_dir_all(&legacy).await {
        Ok(()) => {
            info!("[NRC Assets] Removed old asset copy {}", legacy.display());
            true
        }
        Err(e) => {
            warn!("Could not remove old NRC asset copy {}: {}", legacy.display(), e);
            false
        }
    }
}
