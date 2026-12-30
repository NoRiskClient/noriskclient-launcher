use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::api::mc_api::MinecraftApiService;
use crate::minecraft::downloads::forge_libraries_download::{required_java, ForgeLibrariesDownload};
use crate::minecraft::downloads::java_download::{java_architecture, JavaDownloadService};
use crate::minecraft::downloads::mc_assets_download::MinecraftAssetsDownloadService;
use crate::minecraft::downloads::mc_client_download::MinecraftClientDownloadService;
use crate::minecraft::downloads::mc_libraries_download::MinecraftLibrariesDownloadService;
use crate::minecraft::downloads::mc_natives_download::MinecraftNativesDownloadService;
use crate::minecraft::dto::piston_meta::PistonMeta;
use crate::minecraft::dto::JavaDistribution;
use crate::minecraft::modloader::patched_jar::built_jar_folders;
use crate::state::profile_state::{get_profile_mod_filename, ModLoader, ModSource, Profile};
use crate::state::state_manager::State;
use crate::utils::download_utils::DownloadUtils;
use crate::utils::mod_cache_cleanup::fabric_cache_folders;
use crate::utils::path_utils;
use crate::utils::system_info::{ARCHITECTURE, OS};
use crate::utils::trash_utils::move_path_to_trash;
use log::{debug, info, warn};
use std::path::{Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

const MOD_CACHE_DIR_NAME: &str = "mod_cache";
const TRASH_CATEGORY: &str = "repair";

pub async fn repair_profile(profile_id: Uuid) -> Result<Vec<String>> {
    info!("Starting repair process for profile {}", profile_id);

    let state = State::get().await?;
    let profile = state.profile_manager.get_profile(profile_id).await?;
    let game_directory = state.profile_manager.calculate_instance_path_for_profile(&profile)?;
    let is_forge_like = matches!(profile.loader, ModLoader::Forge | ModLoader::NeoForge);

    let forgotten = state
        .content_cache
        .forget_file_hashes_in(&LAUNCHER_DIRECTORY.meta_dir())
        .await?;
    debug!("Forgot {} verified files so they are hashed again", forgotten);

    let piston_meta = fetch_piston_meta(&profile.game_version).await?;
    repair_minecraft(&state, &piston_meta).await?;
    repair_java(&profile, &piston_meta).await?;
    if is_forge_like {
        ForgeLibrariesDownload::new()
            .reload_forgeloader(&profile.game_version, profile.loader.as_str())
            .await?;
        trash_all(&built_jar_folders(&LAUNCHER_DIRECTORY.libraries_dir(), &profile.game_version).await?).await?;
    }
    trash_all(&fabric_cache_folders(&game_directory)).await?;
    let broken_mods = repair_mods(&state, &profile, &game_directory).await?;

    info!("Profile repair completed successfully for profile {}", profile_id);
    Ok(broken_mods)
}

async fn trash_all(paths: &[PathBuf]) -> Result<()> {
    for path in paths.iter().filter(|path| path.exists()) {
        move_path_to_trash(path, Some(TRASH_CATEGORY)).await?;
    }
    Ok(())
}

async fn fetch_piston_meta(version_id: &str) -> Result<PistonMeta> {
    let api_service = MinecraftApiService::new();
    let manifest = api_service.get_version_manifest().await?;
    let version = manifest
        .versions
        .iter()
        .find(|v| v.id == version_id)
        .ok_or_else(|| AppError::VersionNotFound(format!("Version {} not found", version_id)))?;
    api_service.get_piston_meta(&version.url).await
}

async fn repair_minecraft(state: &State, piston_meta: &PistonMeta) -> Result<()> {
    let launcher_config = state.config_manager.get_config().await;
    MinecraftLibrariesDownloadService::new()
        .with_verify_hashes(true)
        .with_concurrent_downloads(launcher_config.concurrent_downloads)
        .download_libraries(&piston_meta.libraries)
        .await?;
    MinecraftClientDownloadService::new()
        .download_client(&piston_meta.downloads.client, &piston_meta.id)
        .await?;
    trash_all(&[MinecraftNativesDownloadService::new().version_dir(&piston_meta.id)]).await?;

    let damaged_assets = MinecraftAssetsDownloadService::new().damaged_assets().await;
    info!("Found {} damaged assets", damaged_assets.len());
    trash_all(&damaged_assets).await
}

async fn repair_java(profile: &Profile, piston_meta: &PistonMeta) -> Result<()> {
    if profile.settings.use_custom_java_path {
        return Ok(());
    }
    let version = required_java(
        profile.loader.as_str(),
        &profile.game_version,
        piston_meta.java_version.major_version as u32,
    );
    let architecture = java_architecture(OS, ARCHITECTURE, Some(&piston_meta.java_version.component));
    let java_service = JavaDownloadService::new();
    let runtime = java_service.runtime(&JavaDistribution::Zulu, version, architecture);
    java_service.install_again_on_next_start(&runtime).await
}

async fn repair_mods(state: &State, profile: &Profile, game_directory: &Path) -> Result<Vec<String>> {
    let player_mods = game_directory.join("mods");
    let managed_mods = state.profile_manager.get_profile_mods_path(profile)?;
    if managed_mods != player_mods {
        trash_all(&[managed_mods]).await?;
    }

    for path in cached_mods(state, profile).await {
        if let Err(e) = trash_all(&[path]).await {
            warn!("Could not remove a mod from the cache: {}", e);
        }
    }

    let mut broken_mods = broken_jars(&player_mods).await;
    broken_mods.extend(broken_jars(&game_directory.join("custom_mods")).await);
    trash_all(&broken_mods).await?;
    Ok(broken_mods
        .iter()
        .filter_map(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .collect())
}

pub async fn broken_jars(mods_dir: &Path) -> Vec<PathBuf> {
    let mut broken = Vec::new();
    let Ok(mut entries) = fs::read_dir(mods_dir).await else {
        return broken;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        if path.is_file() && DownloadUtils::is_broken_jar(&path, &path).await {
            broken.push(path);
        }
    }
    broken
}

async fn cached_mods(state: &State, profile: &Profile) -> Vec<PathBuf> {
    let mod_cache_dir = LAUNCHER_DIRECTORY.meta_dir().join(MOD_CACHE_DIR_NAME);
    let mut paths: Vec<PathBuf> = profile
        .mods
        .iter()
        .filter(|mod_info| !matches!(mod_info.source, ModSource::Local { .. }))
        .filter_map(|mod_info| get_profile_mod_filename(&mod_info.source).ok())
        .map(|filename| mod_cache_dir.join(filename))
        .collect();

    let Some(pack_id) = profile.effective_norisk_pack_id().await else {
        return paths;
    };
    match state.norisk_pack_manager.get_config().await.get_resolved_pack_definition(&pack_id) {
        Ok(pack) => paths.extend(pack.mods.iter().filter_map(|norisk_mod| {
            path_utils::get_norisk_mod_cache_path(norisk_mod, &profile.game_version, profile.loader.as_str()).ok()
        })),
        Err(e) => warn!("Failed to get NoRisk pack definition for {}: {}", pack_id, e),
    }
    paths
}
