use crate::commands::pack_rollout_commands::resolve_effective_pack_id;
use crate::error::Result;
use crate::minecraft::downloads::norisk_asset_bucket::{
    DownloadReport, ManifestRequest, MissingAsset, NoriskAssetBucket,
};
use crate::state::state_manager::State;
use crate::utils::disk_space_utils::{format_bytes, DiskSpaceUtils};
use crate::utils::metered_network;
use log::{info, warn};
use rand::Rng;
use std::collections::BTreeSet;
use std::time::Duration;

const STARTUP_DELAY: Duration = Duration::from_secs(15);
const SYNC_INTERVAL_SECS: std::ops::RangeInclusive<u64> = 30 * 60..=60 * 60;
const RETRY_DELAY: Duration = Duration::from_secs(10 * 60);
const WAITING_DELAY: Duration = Duration::from_secs(60);
const MAX_BACKGROUND_DOWNLOADS: usize = 4;
const DISK_SPACE_BUFFER: f64 = 0.25;

enum SyncPass {
    Complete,
    Incomplete,
    Waiting,
}

pub fn spawn() {
    tauri::async_runtime::spawn(async {
        tokio::time::sleep(STARTUP_DELAY).await;
        loop {
            let pass = sync_assets().await.unwrap_or_else(|e| {
                warn!("[Asset Sync] {}", e);
                SyncPass::Incomplete
            });
            tokio::time::sleep(next_pass_in(pass)).await;
        }
    });
}

fn next_pass_in(pass: SyncPass) -> Duration {
    match pass {
        SyncPass::Complete => Duration::from_secs(rand::thread_rng().gen_range(SYNC_INTERVAL_SECS)),
        SyncPass::Incomplete => RETRY_DELAY,
        SyncPass::Waiting => WAITING_DELAY,
    }
}

async fn sync_assets() -> Result<SyncPass> {
    let state = State::get().await?;
    if state.process_manager.is_game_active().await {
        return Ok(SyncPass::Waiting);
    }
    let Some(account) = state.minecraft_account_manager_v2.get_active_account().await? else {
        return Ok(SyncPass::Waiting);
    };
    let is_experimental = state.config_manager.is_experimental_mode().await;
    let request = ManifestRequest::for_account(&account, is_experimental)?;

    let mut result = SyncPass::Complete;
    for bucket_id in used_buckets(&state).await? {
        match sync_bucket(&state, &bucket_id, &request).await {
            Ok(SyncPass::Complete) => {}
            Ok(SyncPass::Waiting) => return Ok(SyncPass::Waiting),
            Ok(SyncPass::Incomplete) => result = SyncPass::Incomplete,
            Err(e) => {
                warn!("[Asset Sync] '{}' failed: {}", bucket_id, e);
                result = SyncPass::Incomplete;
            }
        }
    }
    Ok(result)
}

async fn used_buckets(state: &State) -> Result<BTreeSet<String>> {
    let selected_packs: BTreeSet<String> = state
        .profile_manager
        .list_profiles()
        .await?
        .into_iter()
        .filter_map(|profile| profile.selected_norisk_pack_id)
        .collect();
    let config = state.norisk_pack_manager.get_config().await;

    let mut buckets = BTreeSet::new();
    for pack_id in selected_packs {
        let pack_id = resolve_effective_pack_id(&pack_id).await;
        if let Ok(pack) = config.get_resolved_pack_definition(&pack_id) {
            buckets.extend(pack.assets);
        }
    }
    Ok(buckets)
}

async fn sync_bucket(state: &State, bucket_id: &str, request: &ManifestRequest) -> Result<SyncPass> {
    let bucket = NoriskAssetBucket::new(bucket_id);
    let assets = bucket.fetch_manifest(request).await?;
    let missing = bucket.missing(&assets).await;

    if !missing.is_empty() {
        if metered_network::is_metered().await {
            info!("[Asset Sync] '{}': {} files wait for an unmetered connection", bucket_id, missing.len());
            return Ok(SyncPass::Complete);
        }
        let report = download_missing(state, bucket_id, &bucket, missing).await?;
        if report.failed > 0 {
            return Ok(SyncPass::Incomplete);
        }
        if report.interrupted {
            return Ok(SyncPass::Waiting);
        }
    }

    if state.process_manager.is_game_active().await {
        return Ok(SyncPass::Waiting);
    }
    bucket.remove_unreferenced().await?;
    Ok(SyncPass::Complete)
}

async fn download_missing(
    state: &State,
    bucket_id: &str,
    bucket: &NoriskAssetBucket,
    missing: Vec<MissingAsset>,
) -> Result<DownloadReport> {
    let count = missing.len();
    let size: u64 = missing.iter().map(|asset| asset.size).sum();
    DiskSpaceUtils::ensure_space_for_download(
        NoriskAssetBucket::default_root(),
        size,
        DISK_SPACE_BUFFER,
    )
    .await?;

    info!("[Asset Sync] '{}': {} files missing ({})", bucket_id, count, format_bytes(size));
    let config = state.config_manager.get_config().await;
    let concurrent_downloads = config.concurrent_downloads.min(MAX_BACKGROUND_DOWNLOADS);
    let report = bucket
        .download(missing, concurrent_downloads, None, || {
            state.process_manager.is_game_active()
        })
        .await;
    info!(
        "[Asset Sync] '{}': {} of {} files downloaded, {} reused, {} failed",
        bucket_id, report.downloaded, count, report.reused, report.failed
    );
    Ok(report)
}
