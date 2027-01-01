use crate::commands::file_command; // Added import for file_command
use crate::error::{AppError, CommandError};
use crate::integrations::fabric_manifest::ModConflict;
use crate::integrations::modrinth::{ModrinthFile, ModrinthVersion};
use crate::minecraft::downloads::mod_conflicts;
use crate::integrations::unified_mod::UnifiedVersion; // Added for unified version support
use crate::state::profile_state::{ModLoader, ModSource, Profile};
use crate::integrations::unified_mod::ModPlatform; // Import unified ModPlatform
use crate::state::state_manager::State as AppStateManager;
use crate::utils::datapack_utils::DataPackInfo;
use crate::utils::dropped_content::{self, DroppedKind};
use crate::utils::profile_utils::ContentType;
use crate::utils::hash_utils; // For calculate_sha1
use crate::utils::resourcepack_utils::ResourcePackInfo;
use crate::utils::shaderpack_utils::ShaderPackInfo;
use crate::utils::{datapack_utils, profile_utils, resourcepack_utils, shaderpack_utils};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use tokio::fs;
use uuid::Uuid;

// Updated InstallContentPayload struct
#[derive(Serialize, Deserialize, Debug)]
pub struct InstallContentPayload {
    pub profile_id: Uuid,
    pub project_id: String,
    pub version_id: String,
    pub file_name: String,
    pub download_url: String,
    pub file_hash_sha1: Option<String>,
    pub file_fingerprint: Option<u64>,           // CurseForge fingerprint for update checking
    pub content_name: Option<String>, // Used as mod_name for mods
    pub version_number: Option<String>,
    pub content_type: profile_utils::ContentType, // Use ContentType from profile_utils
    pub loaders: Option<Vec<String>>,             // Added loaders
    pub game_versions: Option<Vec<String>>,       // Added game_versions
    pub source: ModPlatform,                      // Added source to distinguish Modrinth/CurseForge
}

impl InstallContentPayload {
    pub fn for_modrinth_mod(profile_id: Uuid, version: &ModrinthVersion, file: &ModrinthFile) -> Self {
        Self {
            profile_id,
            project_id: version.project_id.clone(),
            version_id: version.id.clone(),
            file_name: file.filename.clone(),
            download_url: file.url.clone(),
            file_hash_sha1: file.hashes.sha1.clone(),
            file_fingerprint: None,
            content_name: Some(version.name.clone()),
            version_number: Some(version.version_number.clone()),
            content_type: ContentType::Mod,
            loaders: Some(version.loaders.clone()),
            game_versions: Some(version.game_versions.clone()),
            source: ModPlatform::Modrinth,
        }
    }

    pub fn target_content_type(&self) -> ContentType {
        let is_mod_or_datapack = matches!(self.content_type, ContentType::Mod | ContentType::DataPack);
        if is_mod_or_datapack && self.has_extension("zip") && self.has_loader(is_datapack_loader) {
            ContentType::DataPack
        } else if is_mod_or_datapack && self.has_extension("jar") && self.has_loader(is_mod_loader) {
            ContentType::Mod
        } else {
            self.content_type.clone()
        }
    }

    fn has_extension(&self, extension: &str) -> bool {
        Path::new(&self.file_name)
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
    }

    fn has_loader(&self, matches: fn(&str) -> bool) -> bool {
        self.loaders.iter().flatten().any(|loader| matches(loader))
    }
}

fn is_datapack_loader(loader: &str) -> bool {
    loader.eq_ignore_ascii_case("datapack")
}

fn is_mod_loader(loader: &str) -> bool {
    ModLoader::from_str(loader).is_ok_and(|loader| loader != ModLoader::Vanilla)
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct UninstallContentPayload {
    profile_id: Uuid,
    mod_id: Option<Uuid>,
    sha1_hash: Option<String>,
    file_path: Option<String>,
    content_type: Option<profile_utils::ContentType>, // Added content_type
                                                      // Add other parameters here later if needed, e.g., content_type (mod, resourcepack, etc.)
}

struct UninstallTarget {
    mod_id: Option<Uuid>,
    sha1_hash: Option<String>,
}

async fn find_mods_to_uninstall(
    profile: &Profile,
    targets: &[UninstallTarget],
) -> crate::error::Result<Vec<Vec<Uuid>>> {
    let mut matches: Vec<Vec<Uuid>> = targets
        .iter()
        .map(|target| profile.matching_mod_ids(target.mod_id, target.sha1_hash.as_deref()))
        .collect();

    let needs_computed_hashes = targets
        .iter()
        .zip(&matches)
        .any(|(target, ids)| ids.is_empty() && target.sha1_hash.is_some())
        && profile.mods.iter().any(|entry| entry.source.sha1().is_none());
    if !needs_computed_hashes {
        return Ok(matches);
    }

    let mut ids_by_hash: HashMap<String, Vec<Uuid>> = HashMap::new();
    for item in load_hashed_mods(profile.id).await? {
        if let (Some(id), Some(hash)) = (managed_mod_id(&item), item.sha1_hash) {
            ids_by_hash.entry(hash).or_default().push(id);
        }
    }
    for (target, ids) in targets.iter().zip(&mut matches) {
        if !ids.is_empty() {
            continue;
        }
        if let Some(found) = target.sha1_hash.as_ref().and_then(|hash| ids_by_hash.get(hash)) {
            ids.clone_from(found);
        }
    }
    Ok(matches)
}

async fn load_hashed_mods(
    profile_id: Uuid,
) -> crate::error::Result<Vec<profile_utils::LocalContentItem>> {
    profile_utils::LocalContentLoader::load_items(profile_utils::LoadItemsParams {
        profile_id,
        content_type: ContentType::Mod,
        calculate_hashes: true,
        fetch_modrinth_data: false,
        cache_behaviour: Default::default(),
    })
    .await
}

fn managed_mod_id(item: &profile_utils::LocalContentItem) -> Option<Uuid> {
    item.id.as_deref().and_then(|id| Uuid::parse_str(id).ok())
}

async fn uninstall_content_internal(
    profile_id: Uuid,
    target: UninstallTarget,
    state_manager: &Arc<AppStateManager>,
    content_type: Option<profile_utils::ContentType>, // Added content_type parameter
) -> crate::error::Result<(usize, usize, bool, bool)> {
    let profile = state_manager
        .profile_manager
        .get_profile(profile_id)
        .await?;

    let targets = [target];
    let mod_ids_to_remove = find_mods_to_uninstall(&profile, &targets).await?.concat();
    let sha1_to_delete = targets[0].sha1_hash.as_deref();

    let mut mod_entries_deleted_count = 0;
    let mut mod_entry_deletion_errors_occurred = false;
    if !mod_ids_to_remove.is_empty() {
        for mod_id in mod_ids_to_remove {
            if let Err(e) = state_manager
                .profile_manager
                .delete_mod(profile_id, mod_id)
                .await
            {
                log::error!(
                    "Internal: Failed to remove mod entry {} (SHA1: {:?}) from profile {}: {}",
                    mod_id,
                    sha1_to_delete,
                    profile_id,
                    e
                );
                mod_entry_deletion_errors_occurred = true;
            } else {
                mod_entries_deleted_count += 1;
            }
        }
    }

    // Part 2: Delete physical files from asset directories
    let mut asset_files_deleted_count = 0;
    let mut asset_file_deletion_errors_occurred = false;

    // Scan directories based on content type
    let should_scan_assets = sha1_to_delete.is_some();

    if should_scan_assets {
        match state_manager
            .profile_manager
            .get_profile_instance_path(profile_id)
            .await
        {
            Ok(profile_instance_path) => {
                let mut dirs_to_scan: Vec<(&str, PathBuf)> = vec![
                    ("shaderpacks", profile_instance_path.join("shaderpacks")),
                    ("resourcepacks", profile_instance_path.join("resourcepacks")),
                    ("datapacks", profile_instance_path.join("datapacks")),
                ];
                for mods_dir in state_manager.profile_manager.mod_scan_dirs(&profile)? {
                    dirs_to_scan.push(("mods", mods_dir));
                }

                // Filter directories based on content_type
                if let Some(ref ct) = content_type {
                    dirs_to_scan = match ct {
                        profile_utils::ContentType::Mod => dirs_to_scan.into_iter().filter(|(name, _)| name == &"mods").collect(),
                        profile_utils::ContentType::ShaderPack => dirs_to_scan.into_iter().filter(|(name, _)| name == &"shaderpacks").collect(),
                        profile_utils::ContentType::ResourcePack => dirs_to_scan.into_iter().filter(|(name, _)| name == &"resourcepacks").collect(),
                        profile_utils::ContentType::DataPack => dirs_to_scan.into_iter().filter(|(name, _)| name == &"datapacks").collect(),
                        _ => dirs_to_scan, // NoRiskMod or others: scan all
                    };
                }

                for (_dir_name, asset_dir_path) in dirs_to_scan {
                    if asset_dir_path.exists() && asset_dir_path.is_dir() {
                        match fs::read_dir(&asset_dir_path).await {
                            Ok(mut entries) => {
                                while let Some(entry_result) =
                                    entries.next_entry().await.map_err(AppError::Io)?
                                {
                                    let file_path = entry_result.path();
                                    if file_path.is_file() {
                                        match hash_utils::calculate_sha1(&file_path).await {
                                            Ok(file_sha1) => {
                                                if Some(file_sha1.as_str()) == sha1_to_delete {
                                                    if let Err(e) = fs::remove_file(&file_path).await {
                                                        log::error!("Internal: Failed to delete asset file {:?}: {}", file_path, e);
                                                        asset_file_deletion_errors_occurred = true;
                                                    } else {
                                                        asset_files_deleted_count += 1;
                                                    }
                                                }
                                            }
                                            Err(e) => log::warn!("Internal: Could not calculate SHA1 for asset file {:?}: {}. Skipping deletion.", file_path, e),
                                        }
                                    }
                                }
                            }
                            Err(e) => log::warn!(
                                "Internal: Could not read asset directory {:?}: {}. Skipping.",
                                asset_dir_path,
                                e
                            ),
                        }
                    }
                }
            }
            Err(e) => {
                log::error!("Internal: Failed to get profile instance path for {} to scan asset dirs: {}. Asset file deletion will be skipped.", profile_id, e);
                asset_file_deletion_errors_occurred = true;
            }
        }
    }
    Ok((
        mod_entries_deleted_count,
        asset_files_deleted_count,
        mod_entry_deletion_errors_occurred,
        asset_file_deletion_errors_occurred,
    ))
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ToggleContentPayload {
    profile_id: Uuid,
    mod_id: Option<Uuid>,
    sha1_hash: Option<String>,
    file_path: Option<String>,
    enabled: bool,
    norisk_mod_identifier: Option<crate::state::profile_state::NoriskModIdentifier>,
    content_type: Option<profile_utils::ContentType>, // Added for targeted toggling
}

/// Helper function to toggle a single asset file (shader, resourcepack, datapack)
async fn toggle_single_asset_file(
    asset_path_str: &str,
    asset_filename_str: &str, // Base name, e.g., "coolpack.zip"
    asset_is_disabled: bool,
    target_enabled_state: bool,
    asset_type_name: &str, // For logging, e.g., "shader pack"
) -> Result<(), AppError> {
    let asset_path = PathBuf::from(asset_path_str);
    log::debug!(
        "Processing {} to toggle: {:?} (current_disabled: {}, target_enabled: {}).",
        asset_type_name,
        asset_path,
        asset_is_disabled,
        target_enabled_state
    );

    // If current disabled state is the inverse of target enabled state, it's already correct.
    // e.g., asset_is_disabled = true, target_enabled_state = false -> already disabled
    // e.g., asset_is_disabled = false, target_enabled_state = true -> already enabled
    if asset_is_disabled == !target_enabled_state {
        log::info!(
            "{} {:?} is already in the desired state (enabled: {}).",
            asset_type_name,
            asset_path,
            target_enabled_state
        );
        return Ok(()); // Already in desired state
    }

    let new_path = if target_enabled_state {
        // To enable: ensure filename does NOT end with .disabled
        // Use the base asset_filename_str. strip_suffix on it is for robustness if it somehow had .disabled
        asset_path.with_file_name(
            asset_filename_str
                .strip_suffix(".disabled")
                .unwrap_or(asset_filename_str),
        )
    } else {
        // To disable: ensure filename DOES end with .disabled
        asset_path.with_file_name(format!("{}.disabled", asset_filename_str))
    };

    log::info!(
        "Toggling {}: {:?} -> {:?}",
        asset_type_name,
        asset_path,
        new_path
    );

    fs::rename(&asset_path, &new_path).await.map_err(|e| {
        log::error!(
            "Failed to toggle {} {:?}: {}",
            asset_type_name,
            asset_path,
            e
        );
        AppError::Io(e) // Or a more specific error type if created
    })
}

use crate::state::profile_state::NoriskModIdentifier;
use std::collections::{HashMap, HashSet};

#[derive(serde::Serialize, Debug)]
pub struct NoriskModChange {
    pub mod_id: String,
    pub enabled: bool,
}

#[derive(serde::Serialize, Debug, Default)]
pub struct BatchToggleResult {
    pub mods_changed: usize,
    pub norisk_changed: Vec<NoriskModChange>,
    pub files_changed: usize,
    pub failed: usize,
}

#[tauri::command]
pub async fn toggle_contents_from_profile(
    payloads: Vec<ToggleContentPayload>,
) -> Result<BatchToggleResult, CommandError> {
    let mut perf = crate::utils::perf_utils::Phase::start("toggle_contents_batch");
    let mut result = BatchToggleResult::default();
    if payloads.is_empty() {
        return Ok(result);
    }

    let state = AppStateManager::get().await.map_err(|e| {
        CommandError::from(AppError::Other(format!("Failed to get internal state: {}", e)))
    })?;

    let mut by_profile: HashMap<Uuid, (Vec<(Uuid, bool)>, Vec<(NoriskModIdentifier, bool)>)> =
        HashMap::new();
    let mut leftovers: Vec<ToggleContentPayload> = Vec::new();
    let mut profiles: HashMap<Uuid, Profile> = HashMap::new();

    for payload in payloads {
        if payload.file_path.is_some() {
            leftovers.push(payload);
            continue;
        }

        if let Some(identifier) = payload.norisk_mod_identifier.clone() {
            by_profile
                .entry(payload.profile_id)
                .or_default()
                .1
                .push((identifier, payload.enabled));
            continue;
        }

        if !profiles.contains_key(&payload.profile_id) {
            let profile = state
                .profile_manager
                .get_profile(payload.profile_id)
                .await
                .map_err(CommandError::from)?;
            profiles.insert(payload.profile_id, profile);
        }

        let mod_ids = profiles[&payload.profile_id]
            .matching_mod_ids(payload.mod_id, payload.sha1_hash.as_deref());
        if mod_ids.is_empty() {
            leftovers.push(payload);
            continue;
        }
        by_profile
            .entry(payload.profile_id)
            .or_default()
            .0
            .extend(mod_ids.into_iter().map(|id| (id, payload.enabled)));
    }

    perf.mark(&format!(
        "grouped {} profile(s), {} leftover(s)",
        by_profile.len(),
        leftovers.len()
    ));

    for (profile_id, (mods, norisk)) in by_profile {
        for enabled in [true, false] {
            let ids: Vec<Uuid> = mods
                .iter()
                .filter(|(_, want)| *want == enabled)
                .map(|(id, _)| *id)
                .collect();
            match state
                .profile_manager
                .set_mods_enabled(profile_id, &ids, enabled)
                .await
            {
                Ok(changed) => result.mods_changed += changed,
                Err(e) => {
                    log::error!("Batch toggle failed for profile {}: {}", profile_id, e);
                    result.failed += ids.len();
                }
            }
        }

        match state
            .profile_manager
            .set_norisk_mod_statuses(profile_id, &norisk)
            .await
        {
            Ok(changed) => result.norisk_changed.extend(changed.into_iter().map(
                |(identifier, enabled)| NoriskModChange { mod_id: identifier.mod_id, enabled },
            )),
            Err(e) => {
                log::error!("Batch norisk toggle failed for profile {}: {}", profile_id, e);
                result.failed += norisk.len();
            }
        }
    }

    perf.mark("profile writes");

    for payload in leftovers {
        match toggle_content_from_profile(payload).await {
            Ok(()) => result.files_changed += 1,
            Err(e) => {
                log::error!("Batch toggle fell back and failed: {}", e.message);
                result.failed += 1;
            }
        }
    }

    perf.mark("leftovers");
    log::info!(
        "Batch toggle: {} mods, {} norisk entries, {} files, {} failed",
        result.mods_changed,
        result.norisk_changed.len(),
        result.files_changed,
        result.failed
    );
    Ok(result)
}

#[tauri::command]
pub async fn toggle_content_from_profile(
    payload: ToggleContentPayload,
) -> Result<(), CommandError> {
    let mut perf = crate::utils::perf_utils::Phase::start("toggle_content");
    log::info!(
        "Attempting to toggle content state: profile_id={}, mod_id={:?}, sha1_hash={:?}, file_path={:?}, enabled={}, norisk_mod_identifier={:?}, content_type={:?}",
        payload.profile_id,
        payload.mod_id,
        payload.sha1_hash,
        payload.file_path,
        payload.enabled,
        payload.norisk_mod_identifier,
        payload.content_type
    );

    // New: Prioritize file_path based toggling for non-Mod content types
    if let Some(ref path_str) = payload.file_path {
        log::info!(
            "Toggling content via direct file path: {} to enabled={}",
            path_str,
            payload.enabled
        );
        return file_command::set_file_enabled(path_str.clone(), payload.enabled).await;
    }

    perf.mark("entry");
    let state_manager = AppStateManager::get().await.map_err(|e| {
        log::error!("Failed to get AppStateManager: {}", e);
        CommandError::from(AppError::Other(format!(
            "Failed to get internal state: {}",
            e
        )))
    })?;

    // Handle NoRisk Pack item toggling if the identifier is provided
    if let Some(norisk_mod_identifier) = payload.norisk_mod_identifier {
        log::info!(
            "Toggling NoRisk Pack item state: profile={}, pack={}, mod={}, disabled={}",
            payload.profile_id,
            norisk_mod_identifier.pack_id,
            norisk_mod_identifier.mod_id,
            !payload.enabled
        );

        // Clone the fields needed for logging
        let pack_id = norisk_mod_identifier.pack_id.clone();
        let mod_id = norisk_mod_identifier.mod_id.clone();

        // Call set_norisk_mod_status with the appropriate parameters
        match state_manager
            .profile_manager
            .set_norisk_mod_status(
                payload.profile_id,
                norisk_mod_identifier.pack_id,
                norisk_mod_identifier.mod_id,
                norisk_mod_identifier.game_version,
                norisk_mod_identifier.loader,
                !payload.enabled, // Note: disabled = !enabled
            )
            .await
        {
            Ok(_) => {
                log::info!(
                    "Successfully toggled NoRisk Pack item state for pack_id={}, mod_id={} to enabled={}",
                    pack_id,
                    mod_id,
                    payload.enabled
                );
                return Ok(());
            }
            Err(e) => {
                log::error!("Failed to toggle NoRisk Pack item state: {}", e);
                return Err(CommandError::from(e));
            }
        }
    }

    let profile = state_manager
        .profile_manager
        .get_profile(payload.profile_id)
        .await
        .map_err(CommandError::from)?;

    let mod_ids = profile.matching_mod_ids(payload.mod_id, payload.sha1_hash.as_deref());
    state_manager
        .profile_manager
        .set_mods_enabled(payload.profile_id, &mod_ids, payload.enabled)
        .await
        .map_err(CommandError::from)?;
    perf.mark("set_mods_enabled");
    let mod_entries_toggled_count = mod_ids.len();

    let current_sha1_hash = match payload.sha1_hash {
        Some(ref hash) => hash.clone(),
        None if mod_entries_toggled_count > 0 => return Ok(()),
        None => {
            log::warn!("No mod entry and no SHA1 hash to toggle in profile {}.", payload.profile_id);
            return Err(CommandError::from(AppError::Other(format!(
                "No content found in profile {} to toggle.",
                payload.profile_id
            ))));
        }
    };

    let mut asset_files_toggled_count = 0;
    let mut asset_file_toggle_errors = false;

    // --- Phase 2: Toggle Asset Files (ShaderPacks, ResourcePacks, DataPacks) ---
    // Only proceed with asset file toggling if a specific asset content_type is given,
    // or if content_type is None (in which case, for safety, we might scan all - though for optimization, we avoid this if possible).
    // For this optimization: if content_type is Some(AssetType), only scan that type.
    // If content_type is Some(Mod) or None, and a mod was already toggled above, we might stop to avoid asset scans.
    // However, if a mod was NOT found by SHA1, and type is None, we might fall back to scanning assets.
    //
    // Revised logic for Phase 2:
    // Only enter this phase if payload.content_type targets an asset type.
    match payload.content_type {
        Some(profile_utils::ContentType::ShaderPack) => {
            log::debug!(
                "Targeted toggle for ShaderPacks with SHA1: {}",
                current_sha1_hash
            );
            match shaderpack_utils::get_shaderpacks_for_profile(&profile, true, true).await {
                Ok(shader_packs) => {
                    for pack_info in shader_packs {
                        if pack_info.sha1_hash.as_deref() == Some(&current_sha1_hash) {
                            match toggle_single_asset_file(
                                &pack_info.path,
                                &pack_info.filename,
                                pack_info.is_disabled,
                                payload.enabled,
                                "shader pack",
                            )
                            .await
                            {
                                Ok(_) => asset_files_toggled_count += 1,
                                Err(_) => asset_file_toggle_errors = true,
                            }
                        }
                    }
                }
                Err(e) => {
                    log::error!(
                        "Failed to list shader packs for profile {}: {}. Skipping shader toggle.",
                        payload.profile_id,
                        e
                    );
                    asset_file_toggle_errors = true;
                }
            }
        }
        Some(profile_utils::ContentType::ResourcePack) => {
            log::debug!(
                "Targeted toggle for ResourcePacks with SHA1: {}",
                current_sha1_hash
            );
            match resourcepack_utils::get_resourcepacks_for_profile(&profile, true, false).await {
                Ok(resource_packs) => {
                    for pack_info in resource_packs {
                        if pack_info.sha1_hash.as_deref() == Some(&current_sha1_hash) {
                            match toggle_single_asset_file(
                                &pack_info.path,
                                &pack_info.filename,
                                pack_info.is_disabled,
                                payload.enabled,
                                "resource pack",
                            )
                            .await
                            {
                                Ok(_) => asset_files_toggled_count += 1,
                                Err(_) => asset_file_toggle_errors = true,
                            }
                        }
                    }
                }
                Err(e) => {
                    log::error!("Failed to list resource packs for profile {}: {}. Skipping resource pack toggle.", payload.profile_id, e);
                    asset_file_toggle_errors = true;
                }
            }
        }
        Some(profile_utils::ContentType::DataPack) => {
            log::debug!(
                "Targeted toggle for DataPacks with SHA1: {}",
                current_sha1_hash
            );
            match datapack_utils::get_datapacks_for_profile(&profile, true, true).await {
                Ok(data_packs) => {
                    for pack_info in data_packs {
                        if pack_info.sha1_hash.as_deref() == Some(&current_sha1_hash) {
                            match toggle_single_asset_file(
                                &pack_info.path,
                                &pack_info.filename,
                                pack_info.is_disabled,
                                payload.enabled,
                                "datapack",
                            )
                            .await
                            {
                                Ok(_) => asset_files_toggled_count += 1,
                                Err(_) => asset_file_toggle_errors = true,
                            }
                        }
                    }
                }
                Err(e) => {
                    log::error!(
                        "Failed to list datapacks for profile {}: {}. Skipping datapack toggle.",
                        payload.profile_id,
                        e
                    );
                    asset_file_toggle_errors = true;
                }
            }
        }
        Some(profile_utils::ContentType::Mod) => {
            log::debug!("Targeted toggle for Mods with SHA1: {}", current_sha1_hash);
            // Check local mod files if no profile mod was toggled
            if mod_entries_toggled_count == 0 {
                match load_hashed_mods(profile.id).await {
                    Ok(local_mods) => {
                        for mod_item in local_mods {
                            if mod_item.sha1_hash.as_deref() != Some(&current_sha1_hash) {
                                continue;
                            }
                            let toggled = match managed_mod_id(&mod_item) {
                                Some(mod_id) => {
                                    state_manager
                                        .profile_manager
                                        .set_mod_enabled(profile.id, mod_id, payload.enabled)
                                        .await
                                }
                                None => {
                                    toggle_single_asset_file(
                                        &mod_item.path_str,
                                        &mod_item.filename,
                                        mod_item.is_disabled,
                                        payload.enabled,
                                        "mod",
                                    )
                                    .await
                                }
                            };
                            match toggled {
                                Ok(_) => asset_files_toggled_count += 1,
                                Err(e) => {
                                    log::error!("Failed to toggle mod {}: {}", mod_item.filename, e);
                                    asset_file_toggle_errors = true;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        log::error!(
                            "Failed to list local mods for profile {}: {}. Skipping local mod toggle.",
                            payload.profile_id, e
                        );
                        asset_file_toggle_errors = true;
                    }
                }
            }
        }
        Some(profile_utils::ContentType::NoRiskMod) => {
            log::debug!(
                "Targeted toggle for NoRiskMod with SHA1: {}",
                current_sha1_hash
            );
            // NoRiskMods are handled differently, not by scanning directories
            // We don't need to scan any asset types for NoRiskMods
            // We'll handle this in the future if needed
        }
        None => {
            // ContentType is None. This case is tricky for optimization.
            // Current "safe" behavior without content_type was to scan all.
            // For this optimization, if mods were checked (Phase 1) and nothing was found,
            // and no specific asset type was given, we might log a warning or error.
            // If a mod WAS found and toggled in Phase 1, we likely don't need to scan assets.
            // However, if a mod was NOT found and no content type was given, we might log a warning or error.
            if mod_entries_toggled_count > 0 {
                log::debug!("ContentType is None, but a mod was found and toggled by SHA1. Skipping asset scans.");
            } else {
                // No mod found by SHA1, and no content type specified.
                // This implies the SHA1 might belong to an unmanaged asset or an asset whose type isn't known by the frontend.
                // To maintain previous exhaustive behavior (at the cost of performance for this specific call),
                // one *could* scan all asset types here as a fallback.
                // However, for the purpose of this specific optimization task, if type is None and no mod matched,
                // we'll assume the frontend should have provided a type if it was an asset.
                // For now, we'll log and the final check will determine if an error is returned.
                log::warn!(
                    "ContentType is None and no Modrinth entry found with SHA1 '{}'. \
                    For targeted asset toggling, provide content_type. \
                    No asset folders will be scanned in this specific optimized path if a mod wasn't found.",
                    current_sha1_hash
                );
            }
        }
    }

    // --- Datapacks: Toggling not yet implemented by SHA1, as they are often not single files with clear SHA1s from Modrinth directly in profile list ---
    // Future: Could scan datapacks directory if needed, similar to uninstall, but toggling implies individual file identity.

    if mod_entries_toggled_count == 0 && asset_files_toggled_count == 0 {
        log::warn!(
            "No Modrinth entries, shader packs, resource packs, or datapacks found with SHA1 '{}' in profile {} to toggle.",
            current_sha1_hash, payload.profile_id
        );
        return Err(CommandError::from(AppError::Other(format!(
            "No content with SHA1 '{}' found in profile {} to toggle (mods, shaders, resourcepacks, datapacks).",
            current_sha1_hash, payload.profile_id
        ))));
    }

    if asset_file_toggle_errors {
        log::error!(
            "One or more errors occurred while toggling content for SHA1 '{}' in profile {}. Toggled files: {}",
            current_sha1_hash, payload.profile_id, asset_files_toggled_count
        );
        return Err(CommandError::from(AppError::Other(format!(
            "Errors occurred while toggling content for profile {}. Check logs.",
            payload.profile_id
        ))));
    }

    log::info!(
        "Content toggle for SHA1 '{}' in profile {} processed. Modrinth entries processed: {}. Asset files (shaders, rpacks, datapacks) processed: {}.", 
        current_sha1_hash, payload.profile_id, mod_entries_toggled_count, asset_files_toggled_count
    );
    Ok(())
}

#[derive(serde::Serialize, Debug, Default)]
pub struct BatchUninstallResult {
    pub mods_removed: usize,
    pub files_deleted: usize,
    pub failed: usize,
}

#[tauri::command]
pub async fn uninstall_contents_from_profile(
    payloads: Vec<UninstallContentPayload>,
) -> Result<BatchUninstallResult, CommandError> {
    let mut perf = crate::utils::perf_utils::Phase::start("uninstall_contents_batch");
    let mut result = BatchUninstallResult::default();
    if payloads.is_empty() {
        return Ok(result);
    }

    let state_manager = AppStateManager::get().await.map_err(|e| {
        CommandError::from(AppError::Other(format!("Failed to get internal state: {}", e)))
    })?;

    let mut direct_paths: Vec<String> = Vec::new();
    let mut by_profile: HashMap<Uuid, (Vec<UninstallTarget>, Option<profile_utils::ContentType>)> =
        HashMap::new();

    for payload in payloads {
        if let Some(path) = payload.file_path {
            direct_paths.push(path);
            continue;
        }
        let entry = by_profile
            .entry(payload.profile_id)
            .or_insert_with(|| (Vec::new(), payload.content_type.clone()));
        entry.0.push(UninstallTarget {
            mod_id: payload.mod_id,
            sha1_hash: payload.sha1_hash,
        });
        if entry.1 != payload.content_type {
            entry.1 = None;
        }
    }

    perf.mark(&format!(
        "grouped {} profile(s), {} direct path(s)",
        by_profile.len(),
        direct_paths.len()
    ));

    for path in direct_paths {
        match fs::remove_file(&path).await {
            Ok(()) => result.files_deleted += 1,
            Err(e) => {
                log::error!("Batch uninstall could not delete {}: {}", path, e);
                result.failed += 1;
            }
        }
    }

    for (profile_id, (targets, content_type)) in by_profile {
        let profile = match state_manager.profile_manager.get_profile(profile_id).await {
            Ok(profile) => profile,
            Err(e) => {
                log::error!("Batch uninstall could not read profile {}: {}", profile_id, e);
                result.failed += targets.len();
                continue;
            }
        };

        let matches = match find_mods_to_uninstall(&profile, &targets).await {
            Ok(matches) => matches,
            Err(e) => {
                log::error!("Batch uninstall could not match mods of {}: {}", profile_id, e);
                result.failed += targets.len();
                continue;
            }
        };
        let mod_ids = matches.concat();
        let hashes: HashSet<String> =
            targets.iter().filter_map(|target| target.sha1_hash.clone()).collect();

        match state_manager
            .profile_manager
            .delete_mods(profile_id, &mod_ids)
            .await
        {
            Ok(removed) => result.mods_removed += removed,
            Err(e) => {
                log::error!("Batch uninstall could not remove mods from {}: {}", profile_id, e);
                result.failed += mod_ids.len();
            }
        }

        let deleted_files = delete_files_by_hash(&state_manager, &profile, &hashes, &content_type)
            .await
            .unwrap_or_else(|e| {
                log::error!("Batch uninstall could not sweep files for {}: {}", profile_id, e);
                Vec::new()
            });
        result.files_deleted += deleted_files.len();
        result.failed += targets
            .iter()
            .zip(&matches)
            .filter(|(target, ids)| {
                let file_deleted =
                    target.sha1_hash.as_ref().is_some_and(|hash| deleted_files.contains(hash));
                ids.is_empty() && !file_deleted
            })
            .count();
    }

    perf.mark("sweep");
    log::info!(
        "Batch uninstall: {} mod entries, {} files, {} failed",
        result.mods_removed,
        result.files_deleted,
        result.failed
    );
    Ok(result)
}

async fn delete_files_by_hash(
    state_manager: &Arc<AppStateManager>,
    profile: &crate::state::profile_state::Profile,
    hashes: &HashSet<String>,
    content_type: &Option<profile_utils::ContentType>,
) -> crate::error::Result<Vec<String>> {
    if hashes.is_empty() {
        return Ok(Vec::new());
    }

    let instance_path = state_manager
        .profile_manager
        .get_profile_instance_path(profile.id)
        .await?;

    let mut dirs_to_scan: Vec<(&str, PathBuf)> = vec![
        ("shaderpacks", instance_path.join("shaderpacks")),
        ("resourcepacks", instance_path.join("resourcepacks")),
        ("datapacks", instance_path.join("datapacks")),
    ];
    for mods_dir in state_manager.profile_manager.mod_scan_dirs(profile)? {
        dirs_to_scan.push(("mods", mods_dir));
    }

    if let Some(ct) = content_type {
        let keep = match ct {
            profile_utils::ContentType::Mod => Some("mods"),
            profile_utils::ContentType::ShaderPack => Some("shaderpacks"),
            profile_utils::ContentType::ResourcePack => Some("resourcepacks"),
            profile_utils::ContentType::DataPack => Some("datapacks"),
            _ => None,
        };
        if let Some(keep) = keep {
            dirs_to_scan.retain(|(name, _)| *name == keep);
        }
    }

    let mut deleted = Vec::new();
    for (_, dir) in dirs_to_scan {
        let Ok(mut entries) = fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Ok(hash) = hash_utils::calculate_sha1(&path).await else {
                continue;
            };
            if !hashes.contains(&hash) {
                continue;
            }
            match fs::remove_file(&path).await {
                Ok(()) => deleted.push(hash),
                Err(e) => log::error!("Could not delete {:?}: {}", path, e),
            }
        }
    }

    Ok(deleted)
}

#[tauri::command]
pub async fn uninstall_content_from_profile(
    payload: UninstallContentPayload,
) -> Result<(), CommandError> {
    log::info!(
        "Uninstall command received: profile_id={}, mod_id={:?}, sha1_hash={:?}, file_path={:?}",
        payload.profile_id,
        payload.mod_id,
        payload.sha1_hash,
        payload.file_path
    );

    let state_manager = AppStateManager::get().await.map_err(|e| {
        log::error!("Failed to get AppStateManager: {}", e);
        CommandError::from(AppError::Other(format!(
            "Failed to get internal state: {}",
            e
        )))
    })?;

    if let Some(path_to_delete) = payload.file_path {
        log::info!(
            "Proceeding with uninstallation by file_path: {}",
            path_to_delete
        );
        match file_command::delete_file(path_to_delete.clone()).await {
            Ok(_) => {
                log::info!(
                    "Successfully deleted file {} for profile {}",
                    path_to_delete,
                    payload.profile_id
                );
                // Optional: If custom mods deleted by path are also tracked in profile.mods
                // (e.g., as ModSource::Local with a matching path), you might want to
                // remove that entry here. This example assumes direct file deletion is sufficient
                // for items uninstalled via path.
                // Example: state_manager.profile_manager.remove_mod_by_path(payload.profile_id, &path_to_delete).await?;
                return Ok(()); // Successfully deleted by path
            }
            Err(e) => {
                log::error!(
                    "Failed to delete file {} for profile {}: {:?}",
                    path_to_delete,
                    payload.profile_id,
                    e
                );
                // Decide on error handling: return error directly or fall back to SHA1 if available?
                // For now, return error directly if path deletion fails.
                return Err(CommandError::from(e));
            }
        }
    } else if payload.mod_id.is_some() || payload.sha1_hash.is_some() {
        let target = UninstallTarget {
            mod_id: payload.mod_id,
            sha1_hash: payload.sha1_hash,
        };
        let description = format!("mod_id={:?}, sha1_hash={:?}", target.mod_id, target.sha1_hash);
        log::info!("Proceeding with uninstallation by {}", description);

        match uninstall_content_internal(
            payload.profile_id,
            target,
            &state_manager,
            payload.content_type,
        )
        .await
        {
            Ok((mod_count, asset_count, mod_errors, asset_errors)) => {
                if mod_count == 0 && asset_count == 0 {
                    log::warn!(
                        "No mod entries or asset files found with {} in profile {}.",
                        description, payload.profile_id
                    );
                    return Err(CommandError::from(AppError::Other(format!(
                        "No content found with {} for profile {}.",
                        description, payload.profile_id
                    ))));
                }
                if mod_errors || asset_errors {
                    log::error!(
                        "One or more errors occurred during SHA1 uninstallation for profile {}. ModOK: {}, AssetOK: {}. ModErr: {}, AssetErr: {}", 
                        payload.profile_id, mod_count > 0 && !mod_errors, asset_count > 0 && !asset_errors, mod_errors, asset_errors
                    );
                    return Err(CommandError::from(AppError::Other(format!(
                        "Errors occurred while uninstalling content by SHA1 for profile {}. Check logs.",
                        payload.profile_id
                    ))));
                }
                log::info!(
                    "SHA1 uninstallation for profile {} completed. Mod entries removed: {}. Asset files removed: {}.", 
                    payload.profile_id, mod_count, asset_count
                );
                Ok(())
            }
            Err(e) => {
                log::error!(
                    "Error during SHA1 uninstallation for profile {}: {}",
                    payload.profile_id,
                    e
                );
                Err(CommandError::from(e))
            }
        }
    } else {
        // Handle other uninstall criteria in the future or return error
        log::warn!("No mod_id, SHA1 hash or file_path provided and no other uninstall criteria met for profile {}.", payload.profile_id);
        Err(CommandError::from(AppError::Other(
            "No valid uninstallation criteria provided.".to_string(),
        )))
    }
}

#[tauri::command]
pub async fn copy_contents_to_profile(
    request: crate::utils::content_copy::CopyContentsRequest,
) -> Result<crate::utils::content_copy::CopyContentsResult, CommandError> {
    Ok(crate::utils::content_copy::copy_contents(request).await?)
}

#[derive(Serialize, Debug)]
pub struct InstalledContent {
    content_type: ContentType,
    missing_dependencies: Vec<String>,
}

#[tauri::command]
pub async fn install_content_to_profile(
    payload: InstallContentPayload,
) -> Result<InstalledContent, CommandError> {
    let content_type = payload.target_content_type();
    log::info!(
        "Executing install_content_to_profile for profile {} with content type {:?} from source {:?}",
        payload.profile_id,
        content_type,
        payload.source
    );

    let mut missing_dependencies = Vec::new();
    let installed: Result<(), CommandError> = match content_type {
        profile_utils::ContentType::Mod => {
            match payload.source {
                ModPlatform::Modrinth | ModPlatform::CurseForge => {
                    let platform_name = match payload.source {
                        ModPlatform::Modrinth => "Modrinth",
                        ModPlatform::CurseForge => "CurseForge",
                    };

                    log::info!(
                        "Attempting to install mod from {} using ProfileManager::add_mod_from_payload",
                        platform_name
                    );

                    // Get profile manager from state
                    let state = crate::state::state_manager::State::get().await?;
                    let profile_manager = &state.profile_manager;

                    // Use the new unified method for both platforms with dependency installation
                    missing_dependencies = profile_manager.add_mod_from_payload(&payload, true).await?;
                    Ok(())
                }
            }
        }
        profile_utils::ContentType::NoRiskMod => {
            log::info!("NoRiskMod installation is not supported via this unified command");
            Err(CommandError::from(AppError::Other(
                "NoRiskMod installation not supported via this command".to_string(),
            )))
        }
        profile_utils::ContentType::ResourcePack => {
            log::info!("Installing ResourcePack from {:?}", payload.source);
            profile_utils::add_content_to_profile(
                payload.profile_id,
                payload.project_id,
                payload.version_id,
                payload.file_name,
                payload.download_url,
                payload.file_hash_sha1,
                payload.content_name,
                payload.version_number,
                profile_utils::ContentType::ResourcePack,
                payload.source,
            )
            .await
            .map_err(CommandError::from)
        }
        profile_utils::ContentType::ShaderPack => {
            log::info!("Installing ShaderPack from {:?}", payload.source);
            profile_utils::add_content_to_profile(
                payload.profile_id,
                payload.project_id,
                payload.version_id,
                payload.file_name,
                payload.download_url,
                payload.file_hash_sha1,
                payload.content_name,
                payload.version_number,
                profile_utils::ContentType::ShaderPack,
                payload.source,
            )
            .await
            .map_err(CommandError::from)
        }
        profile_utils::ContentType::DataPack => {
            log::info!("Installing DataPack from {:?}", payload.source);
            profile_utils::add_content_to_profile(
                payload.profile_id,
                payload.project_id,
                payload.version_id,
                payload.file_name,
                payload.download_url,
                payload.file_hash_sha1,
                payload.content_name,
                payload.version_number,
                profile_utils::ContentType::DataPack,
                payload.source,
            )
            .await
            .map_err(CommandError::from)
        }
    };
    installed.map(|()| InstalledContent {
        content_type,
        missing_dependencies,
    })
}

// --- New Struct and Command for Installing Local Content (e.g., JARs) ---

#[derive(Serialize, Deserialize, Debug)]
pub struct InstallLocalContentPayload {
    profile_id: Uuid,
    file_paths: Vec<String>,
    content_type: profile_utils::ContentType, // Added content_type field
}

#[tauri::command]
pub async fn install_local_content_to_profile(
    payload: InstallLocalContentPayload,
) -> Result<(), CommandError> {
    log::info!(
        "Executing install_local_content_to_profile for profile {} with {} file paths and content type {:?}.",
        payload.profile_id,
        payload.file_paths.len(),
        payload.content_type
    );

    let state_manager = AppStateManager::get().await?;

    match payload.content_type {
        profile_utils::ContentType::Mod => {
            log::info!(
                "Processing local file installation as Mod for profile {}.",
                payload.profile_id
            );
            let mod_file_paths: Vec<String> = payload
                .file_paths
                .into_iter()
                .filter(|path_str| {
                    let lower_path = path_str.to_lowercase();
                    let enabled_path = lower_path.strip_suffix(".disabled").unwrap_or(&lower_path);
                    enabled_path.ends_with(".jar") || enabled_path.ends_with(".zip")
                })
                .collect();

            if mod_file_paths.is_empty() {
                log::info!("No mod files found in the provided paths for profile {} to import as Mod.", payload.profile_id);
                return Ok(()); // No compatible files to process for Mod type
            }

            log::info!(
                "Found {} mod files from input to import as Mod for profile {}.",
                mod_file_paths.len(),
                payload.profile_id
            );

            let tauri_file_paths: Vec<tauri_plugin_fs::FilePath> = mod_file_paths
                .iter()
                .map(|path_str| tauri_plugin_fs::FilePath::Path(PathBuf::from(path_str)))
                .collect();

            state_manager
                .profile_manager
                .import_local_mods_to_profile(payload.profile_id, tauri_file_paths)
                .await?;
            log::info!(
                "Successfully processed local Mod(s) import for profile {}.",
                payload.profile_id
            );
        }
        profile_utils::ContentType::ResourcePack
        | profile_utils::ContentType::ShaderPack
        | profile_utils::ContentType::DataPack => {
            log::info!(
                "Processing local file installation as {:?} for profile {}.",
                payload.content_type,
                payload.profile_id
            );
            let profile_instance_path = state_manager
                .profile_manager
                .get_profile_instance_path(payload.profile_id)
                .await?;

            let target_subdir_name = match payload.content_type {
                profile_utils::ContentType::ResourcePack => "resourcepacks",
                profile_utils::ContentType::ShaderPack => "shaderpacks",
                profile_utils::ContentType::DataPack => "datapacks",
                _ => unreachable!(), // Already matched by outer arm
            };

            let target_dir = profile_instance_path.join(target_subdir_name);
            if !target_dir.exists() {
                fs::create_dir_all(&target_dir)
                    .await
                    .map_err(AppError::Io)?;
                log::info!("Created directory: {:?}", target_dir);
            }

            let mut files_skipped_pre_copy = 0;
            let mut copy_tasks = Vec::new();
            let io_semaphore = state_manager.io_semaphore.clone(); // Clone Arc<Semaphore>

            for path_str in payload.file_paths {
                let source_path = PathBuf::from(&path_str);

                if !source_path.is_file() {
                    log::warn!(
                        "Provided path '{:?}' is not a file or does not exist. Skipping.",
                        source_path
                    );
                    files_skipped_pre_copy += 1;
                    continue;
                }

                let file_name = match source_path.file_name() {
                    Some(name) => name.to_os_string(), // Keep as OsString for PathBuf::join
                    None => {
                        log::error!(
                            "Could not get file name for path: '{}'. Skipping.",
                            path_str
                        );
                        files_skipped_pre_copy += 1;
                        continue;
                    }
                };
                let dest_path = target_dir.join(&file_name);

                if dest_path.exists() {
                    log::warn!(
                        "File {:?} already exists in target directory {:?}. Skipping copy.",
                        dest_path,
                        target_dir
                    );
                    files_skipped_pre_copy += 1;
                    continue;
                }

                // Acquire permit before spawning the task
                let permit = match io_semaphore.clone().acquire_owned().await {
                    Ok(p) => p,
                    Err(_) => {
                        // Semaphore closed error
                        log::error!("Failed to acquire semaphore permit as it might be closed. Halting further copy tasks.");
                        return Err(CommandError::from(AppError::Other(
                            "IO Semaphore closed, cannot proceed with file copies.".to_string(),
                        )));
                    }
                };

                let current_source_path = source_path.clone();
                let current_dest_path = dest_path.clone();

                copy_tasks.push(tokio::spawn(async move {
                    let _permit_guard = permit; // Permit is moved into the task and dropped when the task finishes.

                    match fs::copy(&current_source_path, &current_dest_path).await {
                        Ok(_) => {
                            log::info!(
                                "Copied local content file {:?} to {:?}",
                                current_source_path,
                                current_dest_path
                            );
                            Ok(current_dest_path) // Return Ok(dest_path) for logging or tracking
                        }
                        Err(e) => {
                            log::error!(
                                "Failed to copy file {:?} to {:?}: {}",
                                current_source_path,
                                current_dest_path,
                                e
                            );
                            Err(AppError::Io(e)) // Propagate the specific error
                        }
                    }
                }));
            }

            let mut successful_copies = 0;
            let mut failed_copies = 0;
            let mut task_results = Vec::new();

            for task_handle in copy_tasks {
                match task_handle.await {
                    // This handles JoinError (task panicked)
                    Ok(Ok(copied_path)) => {
                        // Task completed, fs::copy was Ok
                        task_results.push(Ok(copied_path));
                        successful_copies += 1;
                    }
                    Ok(Err(app_err)) => {
                        // Task completed, fs::copy returned an AppError
                        task_results.push(Err(app_err));
                        failed_copies += 1;
                    }
                    Err(join_err) => {
                        // Task panicked or was cancelled
                        log::error!("A copy task panicked or was cancelled: {}", join_err);
                        task_results.push(Err(AppError::Other(format!(
                            "Copy task failed: {}",
                            join_err
                        ))));
                        failed_copies += 1;
                    }
                }
            }

            log::info!(
                "Finished copy operations for {:?}. Successful copies: {}. Failed copies: {}. Skipped pre-copy: {}. Profile: {}.",
                payload.content_type, successful_copies, failed_copies, files_skipped_pre_copy, payload.profile_id
            );

            if failed_copies > 0 {
                let error_messages: Vec<String> = task_results
                    .iter()
                    .filter_map(|r| r.as_ref().err().map(|e| e.to_string()))
                    .collect();
                return Err(CommandError::from(AppError::Other(format!(
                    "{} file(s) failed to copy for profile {}. Errors: [{}]",
                    failed_copies,
                    payload.profile_id,
                    error_messages.join("; ")
                ))));
            }
        }
        profile_utils::ContentType::NoRiskMod => {
            log::error!(
                "ContentType::NoRiskMod is not supported for local installation via this command. Profile: {}",
                payload.profile_id
            );
            return Err(CommandError::from(AppError::Other(
                "Local installation of NoRiskMod content type is not supported.".to_string(),
            )));
        }
    }

    // Emit event to trigger UI update for this profile, so the frontend can refresh.
    if let Err(e) = state_manager
        .event_state
        .trigger_profile_update(payload.profile_id)
        .await
    {
        log::error!(
            "Failed to emit TriggerProfileUpdate event for profile {} after local content install: {}",
            payload.profile_id,
            e
        );
        // Do not fail the entire command if event emission fails, log and continue.
    }

    log::info!(
        "Successfully processed request to install local content (JARs) for profile {}.",
        payload.profile_id
    );
    Ok(())
}

#[tauri::command]
pub async fn detect_dropped_content(file_paths: Vec<PathBuf>) -> Vec<DroppedKind> {
    futures::future::join_all(file_paths.iter().map(|path| dropped_content::detect(path))).await
}

#[tauri::command]
pub async fn import_schematics_to_profile(
    profile_id: Uuid,
    file_paths: Vec<PathBuf>,
) -> Result<(), CommandError> {
    let instance = AppStateManager::get()
        .await?
        .profile_manager
        .get_profile_instance_path(profile_id)
        .await?;
    Ok(dropped_content::copy_schematics(&instance, &file_paths).await?)
}

// --- New Struct and Command for Switching Content Version ---

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SwitchContentVersionPayload {
    pub profile_id: Uuid,
    pub content_type: profile_utils::ContentType,
    pub current_item_details: Option<profile_utils::LocalContentItem>, // Pass the whole item
    pub new_version_details: UnifiedVersion, // Unified version details for any platform
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ToggleModUpdatesPayload {
    pub profile_id: Uuid,
    pub mod_id: Uuid,
    pub updates_enabled: bool,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct BulkToggleModUpdatesPayload {
    pub profile_id: Uuid,
    pub mod_updates: Vec<BulkModUpdateEntry>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct BulkModUpdateEntry {
    pub mod_id: Uuid,
    pub updates_enabled: bool,
}

#[derive(serde::Serialize, Debug, Default)]
pub struct BatchUpdateResult {
    pub applied: Vec<usize>,
    pub failed: Vec<usize>,
    pub missing_dependencies: Vec<String>,
}

#[tauri::command]
pub async fn update_contents_from_profile(
    payloads: Vec<SwitchContentVersionPayload>,
) -> Result<BatchUpdateResult, CommandError> {
    let mut perf = crate::utils::perf_utils::Phase::start("update_contents_batch");
    let mut result = BatchUpdateResult::default();
    if payloads.is_empty() {
        return Ok(result);
    }

    let state = AppStateManager::get().await.map_err(|e| {
        CommandError::from(AppError::Other(format!("Failed to get internal state: {}", e)))
    })?;

    let mut by_profile: HashMap<Uuid, Vec<usize>> = HashMap::new();
    let mut leftovers: Vec<usize> = Vec::new();

    for (slot, payload) in payloads.iter().enumerate() {
        let managed_mod = payload.content_type == profile_utils::ContentType::Mod
            && payload
                .current_item_details
                .as_ref()
                .map_or(false, |item| item.id.is_some());
        if managed_mod {
            by_profile.entry(payload.profile_id).or_default().push(slot);
        } else {
            leftovers.push(slot);
        }
    }

    perf.mark(&format!(
        "grouped {} profile(s), {} leftover(s)",
        by_profile.len(),
        leftovers.len()
    ));

    for (profile_id, slots) in by_profile {
        let group: Vec<&SwitchContentVersionPayload> =
            slots.iter().map(|slot| &payloads[*slot]).collect();
        match state
            .profile_manager
            .update_mods_with_switch_payloads(profile_id, &group)
            .await
        {
            Ok((applied, missing)) => {
                result.missing_dependencies.extend(missing);
                let done: HashSet<usize> = applied.iter().copied().collect();
                for (offset, slot) in slots.iter().enumerate() {
                    if done.contains(&offset) {
                        result.applied.push(*slot);
                    } else {
                        result.failed.push(*slot);
                    }
                }
            }
            Err(e) => {
                log::error!("Batch update failed for profile {}: {}", profile_id, e);
                result.failed.extend(slots);
            }
        }
    }

    perf.mark("profile writes");

    for slot in leftovers {
        match switch_content_version(payloads[slot].clone()).await {
            Ok(missing) => {
                result.missing_dependencies.extend(missing);
                result.applied.push(slot);
            }
            Err(e) => {
                log::error!("Batch update fell back and failed: {}", e.message);
                result.failed.push(slot);
            }
        }
    }

    perf.mark("leftovers");
    result.applied.sort_unstable();
    result.failed.sort_unstable();
    log::info!(
        "Batch update: {} applied, {} failed",
        result.applied.len(),
        result.failed.len()
    );
    Ok(result)
}

#[tauri::command]
pub async fn find_mod_conflicts(profile_id: Uuid) -> Result<Vec<ModConflict>, CommandError> {
    let state = AppStateManager::get().await?;
    let profile = state.profile_manager.get_profile(profile_id).await?;
    Ok(mod_conflicts::find_in_profile(&state, &profile).await?)
}

#[tauri::command]
pub async fn switch_content_version(
    payload: SwitchContentVersionPayload,
) -> Result<Vec<String>, CommandError> {
    let current_item_details = payload.current_item_details.as_ref().ok_or_else(|| {
        AppError::InvalidInput("Missing current_item_details in payload.".to_string())
    })?;

    log::info!(
        "Attempting to switch content version for item '{}' (ContentType: {:?}, ID: {:?}) in profile {}",
        current_item_details.filename.clone(),
        payload.content_type,
        current_item_details.id.clone(),
        payload.profile_id
    );

    let state_manager = AppStateManager::get().await?;

    // Get platform from unified version
    let platform = payload.new_version_details.source.clone();

    log::info!(
        "Using platform {:?} for version switch",
        platform
    );

    match payload.content_type {
        profile_utils::ContentType::Mod => {
            if current_item_details.id.is_some() {
                // Use the new unified method for managed mods
                log::info!("Using unified method for managed mod update");
                state_manager
                    .profile_manager
                    .update_mod_with_switch_content_version_payload(
                        payload.profile_id,
                        &payload,
                    )
                    .await
                    .map_err(CommandError::from)
            } else {
                // Local/custom mod file: replace the JAR in-place using the selected version
                let primary_file = payload.new_version_details.files.iter()
                    .find(|f| f.primary)
                    .or_else(|| payload.new_version_details.files.first())
                    .ok_or_else(|| AppError::InvalidInput("Selected unified version has no files".to_string()))?;

                log::info!(
                    "Switching local mod '{}' to version '{}' ({})",
                    current_item_details.filename.clone(),
                    payload.new_version_details.name,
                    payload.new_version_details.id
                );

                crate::utils::path_utils::download_and_replace_file(
                    &current_item_details.path_str,
                    &primary_file.filename,
                    &primary_file.url,
                    primary_file.hashes.get("sha1").map(|x| x.as_str()),
                ).await?;

                Ok(Vec::new())
            }
        }
        profile_utils::ContentType::ResourcePack => {
            let profile = state_manager
                .profile_manager
                .get_profile(payload.profile_id)
                .await?;
            let rp_info = ResourcePackInfo {
                filename: current_item_details.filename.clone(),
                path: current_item_details.path_str.clone(),
                sha1_hash: current_item_details.sha1_hash.clone(),
                file_size: current_item_details.file_size,
                is_disabled: current_item_details.is_disabled,
                modrinth_info: None,
            };

            log::info!(
                "Switching ResourcePack version for file: {}",
                rp_info.filename
            );

            // Convert UnifiedVersion to ModrinthVersion using the From trait
            let modrinth_version: crate::integrations::modrinth::ModrinthVersion = payload.new_version_details.clone().into();

            resourcepack_utils::update_resourcepack_from_modrinth(
                &profile,
                &rp_info,
                &modrinth_version,
            )
            .await?;
            Ok(Vec::new())
        }
        profile_utils::ContentType::ShaderPack => {
            let profile = state_manager
                .profile_manager
                .get_profile(payload.profile_id)
                .await?;
            let sp_info = ShaderPackInfo {
                filename: current_item_details.filename.clone(),
                path: current_item_details.path_str.clone(),
                sha1_hash: current_item_details.sha1_hash.clone(),
                file_size: current_item_details.file_size,
                is_disabled: current_item_details.is_disabled,
                modrinth_info: None,
            };

            log::info!(
                "Switching ShaderPack version for file: {}",
                sp_info.filename
            );

            // Convert UnifiedVersion to ModrinthVersion using the From trait
            let modrinth_version: crate::integrations::modrinth::ModrinthVersion = payload.new_version_details.clone().into();

            shaderpack_utils::update_shaderpack_from_modrinth(
                &profile,
                &sp_info,
                &modrinth_version,
            )
            .await?;
            Ok(Vec::new())
        }
        profile_utils::ContentType::DataPack => {
            let profile = state_manager
                .profile_manager
                .get_profile(payload.profile_id)
                .await?;
            let dp_info = DataPackInfo {
                filename: current_item_details.filename.clone(),
                path: current_item_details.path_str.clone(),
                sha1_hash: current_item_details.sha1_hash.clone(),
                file_size: current_item_details.file_size,
                is_disabled: current_item_details.is_disabled,
                modrinth_info: None,
            };

            log::info!("Switching DataPack version for file: {}", dp_info.filename);

            // Convert UnifiedVersion to ModrinthVersion using the From trait
            let modrinth_version: crate::integrations::modrinth::ModrinthVersion = payload.new_version_details.clone().into();

            datapack_utils::update_datapack_from_modrinth(&profile, &dp_info, &modrinth_version)
                .await?;
            Ok(Vec::new())
        }
        profile_utils::ContentType::NoRiskMod => {
            log::error!("Switching version for NoRiskMod is not supported via this command.");
            Err(CommandError::from(AppError::InvalidOperation(
                "NoRiskMod versions are managed by pack configuration.".to_string(),
            )))
        }
    }
}

#[tauri::command]
pub async fn toggle_mod_updates(
    payload: ToggleModUpdatesPayload,
) -> Result<(), CommandError> {
    // For backwards compatibility, convert single mod request to bulk request
    let bulk_payload = BulkToggleModUpdatesPayload {
        profile_id: payload.profile_id,
        mod_updates: vec![BulkModUpdateEntry {
            mod_id: payload.mod_id,
            updates_enabled: payload.updates_enabled,
        }],
    };

    bulk_toggle_mod_updates(bulk_payload).await
}

#[tauri::command]
pub async fn bulk_toggle_mod_updates(
    payload: BulkToggleModUpdatesPayload,
) -> Result<(), CommandError> {
    log::info!(
        "Attempting to bulk toggle mod updates: profile_id={}, mod_count={}",
        payload.profile_id,
        payload.mod_updates.len()
    );

    let state_manager = AppStateManager::get().await.map_err(|e| {
        log::error!("Failed to get AppStateManager: {}", e);
        CommandError::from(AppError::Other(format!(
            "Failed to get internal state: {}",
            e
        )))
    })?;

    // Get the profile to validate mods exist
    let profile = state_manager
        .profile_manager
        .get_profile(payload.profile_id)
        .await
        .map_err(CommandError::from)?;

    // Validate all mods exist before making any changes
    let mut not_found_mods = Vec::new();
    let mut mods_to_update = Vec::new();

    for mod_update in &payload.mod_updates {
        let mod_entry = profile.mods.iter().find(|m| m.id == mod_update.mod_id);
        match mod_entry {
            Some(mod_entry) => {
                // Only update if the state actually needs to change
                if mod_entry.updates_enabled != mod_update.updates_enabled {
                    mods_to_update.push((mod_update.mod_id, mod_update.updates_enabled));
                } else {
                    log::info!(
                        "Mod {} in profile {} already has updates_enabled={}. Skipping.",
                        mod_entry.id,
                        payload.profile_id,
                        mod_update.updates_enabled
                    );
                }
            }
            None => {
                not_found_mods.push(mod_update.mod_id);
            }
        }
    }

    // Report any mods that weren't found
    if !not_found_mods.is_empty() {
        log::warn!(
            "The following mods were not found in profile {}: {:?}",
            payload.profile_id,
            not_found_mods
        );
        return Err(CommandError::from(AppError::NotFound(format!(
            "Some mods not found in profile: {:?}",
            not_found_mods
        ))));
    }

    // If no mods need updating, we're done
    if mods_to_update.is_empty() {
        log::info!("No mods in profile {} need updating.", payload.profile_id);
        return Ok(());
    }

    let mut perf = crate::utils::perf_utils::Phase::start("bulk_toggle_mod_updates");
    let mut update_errors: Vec<(Uuid, String)> = Vec::new();

    for wanted in [true, false] {
        let ids: Vec<Uuid> = mods_to_update
            .iter()
            .filter(|(_, enabled)| *enabled == wanted)
            .map(|(id, _)| *id)
            .collect();
        if ids.is_empty() {
            continue;
        }

        if let Err(e) = state_manager
            .profile_manager
            .set_mods_updates_enabled(payload.profile_id, &ids, wanted)
            .await
        {
            log::error!(
                "Failed to toggle updates for {} mod(s) in profile {}: {}",
                ids.len(),
                payload.profile_id,
                e
            );
            update_errors.extend(ids.into_iter().map(|id| (id, e.to_string())));
        }
    }

    perf.mark("bulk write");

    if !update_errors.is_empty() {
        return Err(CommandError::from(AppError::Other(format!(
            "Some mod updates failed: {:?}",
            update_errors
        ))));
    }

    log::info!(
        "Successfully completed bulk toggle for {} mods in profile {}",
        payload.mod_updates.len(),
        payload.profile_id
    );

    Ok(())
}

