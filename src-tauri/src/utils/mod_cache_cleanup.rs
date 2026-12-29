use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::AppError;
use crate::integrations::norisk_packs;
use crate::minecraft::downloads::profile_mod_links::{profile_links_root, remove_links_without_mod};
use crate::minecraft::launch::launch_summary::{format_duration, LaunchSummary};
use crate::state::state_manager::State;
use crate::utils::download_utils::DownloadUtils;
use crate::utils::file_utils::{remove_matching_older_than, write_atomic, ONE_DAY};
use crate::utils::trash_utils;
use futures::StreamExt;
use serde::Serialize;
use std::collections::HashSet;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::fs;
use zip::ZipArchive;

const CLEANUP_INTERVAL_MS: i64 = 24 * 3600 * 1000; // 24h
const FABRIC_CACHE_DIR: &str = ".fabric";
const FABRIC_GAME_COPIES: &str = "remappedJars";
const FABRIC_UNPACKED_MODS: &str = "processedMods";
const LAST_JAR_CHECK: &str = ".nrc-last-check";
const CONCURRENT_JAR_CHECKS: usize = 16;
const FILE_TIME_PRECISION: Duration = Duration::from_secs(2);

/// Every filename that ANY profile or ANY pack could place in mod_cache.
/// Pure, in-memory (config + profiles); no FS, no network. Superset keep-set.
pub async fn expected_cache_filenames(state: &State) -> HashSet<String> {
    let mut set = HashSet::new();

    // 1. All packs (resolved) × all mods × all mc/loader targets
    let config = state.norisk_pack_manager.get_config().await;
    for pack_id in config.packs.keys() {
        let resolved = match config.get_resolved_pack_definition(pack_id) {
            Ok(p) => p,
            Err(_) => continue, // missing parent / circular inheritance → skip
        };
        for entry in &resolved.mods {
            for loader_map in entry.compatibility.values() {
                for target in loader_map.values() {
                    let source = target.source.as_ref().unwrap_or(&entry.source);
                    if let Ok(f) =
                        norisk_packs::get_norisk_pack_mod_filename(source, target, &entry.id)
                    {
                        set.insert(f);
                    }
                }
            }
        }
    }

    // 2. All profiles × their own mods
    set.extend(state.profile_manager.expected_mod_filenames().await);

    set
}

#[derive(Debug, Serialize)]
pub struct ModCacheCleanupStats {
    /// Total `.jar` files scanned in mod_cache.
    pub scanned: usize,
    /// Filenames deleted (orphans not in the keep-set).
    pub deleted: Vec<String>,
    /// Bytes freed by deletions.
    pub freed_bytes: u64,
    /// Files whose deletion failed (e.g. locked by a running instance).
    pub failed: Vec<String>,
    /// True if the keep-set came back empty (config not loaded) → nothing deleted.
    pub skipped_empty_keepset: bool,
}

/// Move mod_cache jars not in the keep-set (orphans = stale/unused versions) to trash.
/// Guard: an empty keep-set means the config never loaded — abort, touch nothing.
pub async fn clean_mod_cache(state: &State) -> Result<ModCacheCleanupStats, AppError> {
    let keep = expected_cache_filenames(state).await;

    let mut stats = ModCacheCleanupStats {
        scanned: 0,
        deleted: Vec::new(),
        freed_bytes: 0,
        failed: Vec::new(),
        skipped_empty_keepset: false,
    };

    if keep.is_empty() {
        log::warn!("[mod_cache] keep-set is empty (config not loaded?) — skipping cleanup");
        stats.skipped_empty_keepset = true;
        return Ok(stats);
    }

    let cache_dir = LAUNCHER_DIRECTORY.meta_dir().join("mod_cache");
    let mut rd = match fs::read_dir(&cache_dir).await {
        Ok(rd) => rd,
        Err(_) => return Ok(stats), // no cache dir yet → nothing to clean
    };

    while let Some(entry) = rd.next_entry().await? {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jar") {
            continue; // only ever touch mod jars
        }
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_string(),
            None => continue,
        };
        stats.scanned += 1;
        if keep.contains(&name) {
            continue;
        }
        // orphan → move to trash (recoverable; retention-purged), not hard-deleted
        let size = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
        match trash_utils::move_path_to_trash(&path, Some("mod_cache")).await {
            Ok(_) => {
                stats.freed_bytes += size;
                stats.deleted.push(name);
            }
            Err(e) => {
                log::warn!("[mod_cache] failed to trash orphan {}: {}", name, e);
                stats.failed.push(name);
            }
        }
    }

    if let Err(e) = remove_links_without_mod(&profile_links_root(), &cache_dir).await {
        log::warn!("[mod_cache] failed to clean the mod links of the profiles: {}", e);
    }

    log::info!(
        "[mod_cache] cleanup: scanned {}, deleted {}, failed {}, freed {} bytes",
        stats.scanned,
        stats.deleted.len(),
        stats.failed.len(),
        stats.freed_bytes
    );
    Ok(stats)
}

/// Debug only: dump the keep-set sorted, to eyeball against the real mod_cache.
#[tauri::command]
pub async fn debug_list_expected_cache_filenames() -> Result<Vec<String>, crate::error::CommandError>
{
    let state = State::get().await?;
    let mut names: Vec<String> = expected_cache_filenames(&state).await.into_iter().collect();
    names.sort();
    log::info!("[mod_cache] expected keep-set: {} filenames", names.len());
    for f in &names {
        log::info!("[mod_cache]   keep: {}", f);
    }
    Ok(names)
}

/// Trash orphaned mod_cache jars (not in the keep-set). Returns what was moved.
#[tauri::command]
pub async fn clean_mod_cache_command() -> Result<ModCacheCleanupStats, crate::error::CommandError> {
    let state = State::get().await?;
    Ok(clean_mod_cache(&state).await?)
}

fn last_cleanup_path() -> PathBuf {
    LAUNCHER_DIRECTORY.meta_dir().join("mod_cache_last_cleanup")
}

fn now_millis() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

async fn cleanup_is_due() -> bool {
    match fs::read_to_string(last_cleanup_path()).await {
        Ok(c) => match c.trim().parse::<i64>() {
            // saturating: future ts (clock skew) or huge-negative corrupt value → no overflow panic
            Ok(last) => now_millis().saturating_sub(last) >= CLEANUP_INTERVAL_MS,
            Err(_) => true, // corrupt → due (fail-open: cleanup is cheap+safe)
        },
        Err(_) => true, // no record → due
    }
}

async fn stamp_cleanup_now() {
    let path = last_cleanup_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent).await;
    }
    let _ = fs::write(&path, now_millis().to_string()).await;
}

pub async fn remove_stale_parts(dir: &Path) -> u32 {
    remove_matching_older_than(dir, ONE_DAY, |path| path.extension().is_some_and(|extension| extension == "part")).await
}

pub async fn remove_broken_fabric_files(game_directory: &Path, game_version: &str, summary: &LaunchSummary) {
    let unpacked_mods = game_directory.join(FABRIC_CACHE_DIR).join(FABRIC_UNPACKED_MODS);
    summary.launch_step("check unpacked mods", remove_broken_jars(&unpacked_mods)).await;
    summary
        .launch_step("check game copy", remove_damaged_game_copies(game_directory, game_version))
        .await;
}

pub async fn remove_broken_jars(dir: &Path) {
    let started = SystemTime::now();
    let last_check = last_jar_check(dir).await;
    let jars = jars_written_since(dir.to_path_buf(), last_check).await;
    let checked = jars.len();
    if checked == 0 {
        return;
    }
    let results: Vec<(bool, Duration)> = futures::stream::iter(jars)
        .map(|path| async move {
            let start = Instant::now();
            let settled = !DownloadUtils::is_broken_jar(&path, &path).await || remove_broken_jar(&path).await;
            (settled, start.elapsed())
        })
        .buffer_unordered(CONCURRENT_JAR_CHECKS)
        .collect()
        .await;
    let slowest = results.iter().map(|(_, elapsed)| *elapsed).max().unwrap_or_default();
    log::info!(
        "Checked {} unpacked mods, slowest {}",
        checked,
        format_duration(slowest.as_millis())
    );
    if results.iter().all(|(settled, _)| *settled) {
        remember_jar_check(dir, started).await;
    }
}

async fn last_jar_check(dir: &Path) -> Option<SystemTime> {
    let millis = fs::read_to_string(dir.join(LAST_JAR_CHECK)).await.ok()?.parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_millis(millis))
}

async fn remember_jar_check(dir: &Path, started: SystemTime) {
    let millis = started.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    if let Err(e) = write_atomic(&dir.join(LAST_JAR_CHECK), millis.to_string()).await {
        log::warn!("Could not remember the check of the unpacked mods: {}", e);
    }
}

async fn jars_written_since(dir: PathBuf, last_check: Option<SystemTime>) -> Vec<PathBuf> {
    let checked_before = last_check.and_then(|time| time.checked_sub(FILE_TIME_PRECISION));
    let is_new = move |entry: &std::fs::DirEntry| {
        let written = entry.metadata().and_then(|metadata| metadata.modified());
        !matches!((written, checked_before), (Ok(written), Some(checked)) if written < checked)
    };
    tokio::task::spawn_blocking(move || {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(is_new)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "jar"))
            .collect()
    })
    .await
    .unwrap_or_default()
}

pub async fn check_unpacked_mods_again(game_directory: &Path) {
    let last_check = game_directory.join(FABRIC_CACHE_DIR).join(FABRIC_UNPACKED_MODS).join(LAST_JAR_CHECK);
    match fs::remove_file(&last_check).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            log::warn!("Could not forget the check of the unpacked mods: {}", e);
        }
        _ => {}
    }
}

async fn remove_broken_jar(path: &Path) -> bool {
    match fs::remove_file(path).await {
        Ok(()) => {
            log::info!("Removed broken jar {:?}", path);
            true
        }
        Err(e) => {
            log::warn!("Could not remove broken jar {:?}: {}", path, e);
            false
        }
    }
}

pub async fn remove_damaged_game_copies(game_directory: &Path, game_version: &str) {
    let copies = game_directory.join(FABRIC_CACHE_DIR).join(FABRIC_GAME_COPIES);
    let copy_name = format!("minecraft-{game_version}");
    let damaged = tokio::task::spawn_blocking(move || damaged_game_copies(&copies, &copy_name))
        .await
        .unwrap_or_default();
    for path in damaged {
        remove_broken_jar(&path).await;
    }
}

fn damaged_game_copies(copies: &Path, copy_name: &str) -> Vec<PathBuf> {
    let loader_copy_prefix = format!("{copy_name}-");
    files_in(copies)
        .filter(|dir| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            name == copy_name || name.starts_with(&loader_copy_prefix)
        })
        .flat_map(|dir| files_in(&dir).collect::<Vec<_>>())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jar"))
        .filter(|path| has_damaged_content(path))
        .collect()
}

fn files_in(dir: &Path) -> impl Iterator<Item = PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path())
}

pub async fn is_damaged_jar(jar: &Path) -> bool {
    let jar = jar.to_path_buf();
    tokio::task::spawn_blocking(move || has_damaged_content(&jar))
        .await
        .unwrap_or(false)
}

fn has_damaged_content(jar: &Path) -> bool {
    let Ok(file) = File::open(jar) else {
        return false;
    };
    let Ok(mut archive) = ZipArchive::new(BufReader::new(file)) else {
        return true;
    };
    archive.is_empty() || (0..archive.len()).any(|index| match archive.by_index(index) {
        Ok(mut entry) => std::io::copy(&mut entry, &mut std::io::sink()).is_err(),
        Err(_) => true,
    })
}

pub async fn clear_fabric_cache(game_directory: &Path) -> Result<(), AppError> {
    for cache in [FABRIC_GAME_COPIES, FABRIC_UNPACKED_MODS] {
        match fs::remove_dir_all(game_directory.join(FABRIC_CACHE_DIR).join(cache)).await {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(AppError::Io(e)),
            _ => {}
        }
    }
    Ok(())
}

/// Startup entry: debounced (1×/24h), best-effort. Never panics, swallows all errors.
pub async fn run_startup_cleanup() {
    if !cleanup_is_due().await {
        log::info!("[mod_cache] startup cleanup skipped (ran <24h ago)");
        return;
    }
    let parts = remove_stale_parts(&LAUNCHER_DIRECTORY.meta_dir().join("mod_cache")).await;
    log::info!("[mod_cache] startup cleanup: removed {} unfinished downloads", parts);
    let state = match State::get().await {
        Ok(s) => s,
        Err(e) => {
            log::warn!("[mod_cache] startup cleanup: state unavailable: {}", e);
            return;
        }
    };
    match clean_mod_cache(&state).await {
        Ok(stats) if stats.skipped_empty_keepset => {
            // config not loaded / fresh install → do NOT stamp → retry next startup
            log::info!("[mod_cache] startup cleanup deferred (empty keep-set)");
        }
        Ok(stats) => {
            log::info!(
                "[mod_cache] startup cleanup: deleted {}, failed {}, freed {} bytes",
                stats.deleted.len(),
                stats.failed.len(),
                stats.freed_bytes
            );
            stamp_cleanup_now().await; // stamp only on a real completed run
        }
        Err(e) => log::warn!("[mod_cache] startup cleanup failed: {}", e),
    }
}
