use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use crate::error::{AppError, CommandError};
use crate::minecraft::api::cosmetic_api::{AccountSkin, CosmeticApi};
use crate::minecraft::api::fabric_api::FabricApi;
use crate::minecraft::api::forge_api::ForgeApi;
use crate::minecraft::api::mc_api::MinecraftApiService;
use crate::minecraft::api::neo_forge_api::NeoForgeApi;
use crate::minecraft::api::quilt_api::QuiltApi;
use crate::minecraft::dto::fabric_meta::FabricVersionInfo;
use crate::minecraft::dto::minecraft_profile::MinecraftProfile;
use crate::minecraft::dto::quilt_meta::QuiltVersionInfo;
use crate::minecraft::dto::VersionManifest;
use crate::state::skin_state::MinecraftSkin;
use crate::state::state_manager::State;
use crate::utils::mc_utils;
use log::{debug, error, info, warn};
use std::path::PathBuf;
use uuid::Uuid;

// --- New Imports for add_skin_locally ---
use crate::minecraft::dto::skin_payloads::{
    AddLocalSkinCommandPayload, SkinModelVariant, SkinSource,
};
use crate::utils::mc_utils::{atomic_write, ensure_minecraft_skin, extract_skin_info_from_profile, fetch_account_skin_base64, fetch_skin_base64, fetch_skin_base64_for_uuid, get_base64_from_skin_source, normalize_uuid, skin_pixels};
use chrono::Utc;
use futures::StreamExt;
use std::time::Duration;
// --- End New Imports ---

fn announce_skin_to_norisk(skin_url: Option<String>, skin_variant: &str) {
    let Some(skin_url) = skin_url else {
        debug!("No skin url returned by Mojang, skipping NoRisk announce");
        return;
    };
    let skin_variant = skin_variant.to_string();

    tokio::spawn(async move {
        let announced = async {
            let ctx = crate::commands::request_context::account_ctx(None).await?;
            CosmeticApi::new()
                .announce_skin(&ctx.token, &skin_url, &skin_variant, ctx.is_experimental)
                .await
                .map_err(CommandError::from)
        }
        .await;

        if let Err(e) = announced {
            debug!("Failed to announce skin to NoRisk: {:?}", e);
        }
    });
}

#[tauri::command]
pub async fn get_minecraft_versions() -> Result<VersionManifest, CommandError> {
    debug!("Command called: get_minecraft_versions");
    let api_service = MinecraftApiService::new();
    let result = api_service
        .get_version_manifest()
        .await
        .map_err(|e| e.into());

    if result.is_ok() {
        debug!("Command completed: get_minecraft_versions");
    } else {
        debug!("Command failed: get_minecraft_versions");
    }

    result
}

#[tauri::command]
pub async fn get_fabric_loader_versions(
    minecraft_version: String,
) -> Result<Vec<FabricVersionInfo>, CommandError> {
    let fabric_api = FabricApi::new();
    fabric_api
        .get_loader_versions(&minecraft_version)
        .await
        .map_err(|e| e.into())
}

#[tauri::command]
pub async fn get_quilt_loader_versions(
    minecraft_version: String,
) -> Result<Vec<QuiltVersionInfo>, CommandError> {
    let quilt_api = QuiltApi::new();
    quilt_api
        .get_loader_versions(&minecraft_version)
        .await
        .map_err(|e| e.into())
}

#[tauri::command]
pub async fn get_forge_versions(minecraft_version: String) -> Result<Vec<String>, CommandError> {
    let forge_api = ForgeApi::new();
    let metadata = forge_api
        .get_all_versions()
        .await
        .map_err(CommandError::from)?;

    let filtered_versions = metadata.get_versions_for_minecraft(&minecraft_version);
    Ok(filtered_versions)
}

#[tauri::command]
pub async fn get_neoforge_versions(minecraft_version: String) -> Result<Vec<String>, CommandError> {
    let neo_forge_api = NeoForgeApi::new();
    let metadata = neo_forge_api
        .get_all_versions()
        .await
        .map_err(CommandError::from)?;

    let filtered_versions = metadata.get_versions_for_minecraft(&minecraft_version);
    Ok(filtered_versions)
}

/// Active account UUID + freshly refreshed access token (never the UI's stale copy).
async fn active_skin_credentials() -> Result<(String, String), CommandError> {
    let state = State::get().await?;
    let account = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await?
        .ok_or_else(|| CommandError::from(AppError::NoCredentialsError))?;
    Ok((account.id.to_string(), account.access_token))
}

async fn update_active_skin(uuid: &str, base64_data: String, variant: String, source: &str) {
    if let Ok(state) = State::get().await {
        if let Err(e) = state
            .active_skin_manager
            .set(uuid, base64_data, variant, source)
            .await
        {
            error!("Failed to store active skin after change: {}", e);
            return;
        }
        if let Ok(account_uuid) = Uuid::parse_str(uuid) {
            let _ = state.event_state.skin_changed(Some(account_uuid)).await;
        }
    }
}

#[tauri::command]
pub async fn get_active_skin(
) -> Result<Option<crate::state::active_skin_state::ActiveSkin>, CommandError> {
    let (uuid, _token) = active_skin_credentials().await?;
    let state = State::get().await?;
    if let Some(skin) = state.active_skin_manager.get(&uuid).await {
        return Ok(Some(skin));
    }
    if let Err(e) = state.active_skin_manager.reconcile(&uuid).await {
        warn!("Could not fetch the active skin for {}: {}", uuid, e);
    }
    Ok(state.active_skin_manager.get(&uuid).await)
}

#[tauri::command]
pub async fn get_applied_skin_ids() -> Result<Vec<String>, CommandError> {
    let Some(active) = get_active_skin().await? else {
        return Ok(Vec::new());
    };
    let skins = State::get().await?.skin_manager.get_all_skins().await;
    Ok(active.matching_ids(&skins))
}

const MOJANG_PROFILE_DELAY: chrono::Duration = chrono::Duration::minutes(2);

async fn adopt_skin_changed_elsewhere(uuid: String, profile: MinecraftProfile) -> Result<(), AppError> {
    let (skin_url, variant, _) = extract_skin_info_from_profile(&profile)?;
    let base64_data = fetch_skin_base64(&skin_url).await?;

    if let Some(stored) = State::get().await?.active_skin_manager.get(&uuid).await {
        let just_applied = Utc::now() - stored.updated_at < MOJANG_PROFILE_DELAY;
        let unchanged = stored.variant == variant.to_string()
            && skin_pixels(&stored.base64_data) == skin_pixels(&base64_data);
        if just_applied || unchanged {
            return Ok(());
        }
    }
    update_active_skin(&uuid, base64_data, variant.to_string(), "reconciled").await;
    Ok(())
}

/// Get the current user skin data
#[tauri::command]
pub async fn get_user_skin_data() -> Result<MinecraftProfile, CommandError> {
    let (uuid, _token) = active_skin_credentials().await?;
    debug!("Command called: get_user_skin_data for UUID: {}", uuid);
    let api_service = MinecraftApiService::new();

    let skin_data = match api_service.get_user_profile(&uuid).await {
        Ok(data) => {
            debug!("Successfully retrieved skin data for UUID: {}", uuid);
            data
        }
        Err(e) => {
            debug!("Failed to retrieve skin data for UUID {}: {:?}", uuid, e);
            return Err(CommandError::from(e));
        }
    };

    let profile = skin_data.clone();
    tokio::spawn(async move {
        if let Err(e) = adopt_skin_changed_elsewhere(uuid, profile).await {
            debug!("Could not check for a skin changed elsewhere: {}", e);
        }
    });

    debug!("Command completed: get_user_skin_data");
    Ok(skin_data)
}

/// Get all skins from the local database
#[tauri::command]
pub async fn get_all_skins() -> Result<Vec<MinecraftSkin>, CommandError> {
    debug!("Command called: get_all_skins");

    let state = match State::get().await {
        Ok(s) => s,
        Err(e) => {
            debug!("Failed to get state: {:?}", e);
            return Err(CommandError::from(e));
        }
    };

    let skins = state.skin_manager.get_all_skins().await;
    debug!("Retrieved {} skins from local database", skins.len());

    debug!("Command completed: get_all_skins");
    Ok(skins)
}

const ACCOUNT_SKIN_DOWNLOADS: usize = 6;
const ACCOUNT_SKIN_TIMEOUT: Duration = Duration::from_secs(15);

#[tauri::command]
pub async fn get_account_skins() -> Result<Vec<MinecraftSkin>, CommandError> {
    let ctx = crate::commands::request_context::account_ctx(None).await?;
    let saved = CosmeticApi::new()
        .get_account_skins(&ctx.token, &ctx.account()?, ctx.is_experimental)
        .await?;

    Ok(futures::stream::iter(saved)
        .map(load_account_skin)
        .buffered(ACCOUNT_SKIN_DOWNLOADS)
        .filter_map(futures::future::ready)
        .collect()
        .await)
}

async fn load_account_skin(skin: AccountSkin) -> Option<MinecraftSkin> {
    let base64_data = match tokio::time::timeout(ACCOUNT_SKIN_TIMEOUT, fetch_account_skin_base64(&skin.url)).await {
        Ok(Ok(base64_data)) => base64_data,
        Ok(Err(e)) => {
            warn!("Skipping account skin {}: {}", skin.id, e);
            return None;
        }
        Err(_) => {
            warn!("Skipping account skin {}: download timed out", skin.id);
            return None;
        }
    };
    Some(MinecraftSkin {
        id: skin.id.to_string(),
        name: skin.name,
        base64_data,
        variant: skin.variant.to_string(),
        description: String::new(),
        added_at: Utc::now(),
    })
}

/// Remove a skin from the local database
#[tauri::command]
pub async fn remove_skin(id: String) -> Result<bool, CommandError> {
    debug!("Command called: remove_skin with ID: {}", id);

    // Get skin info before deletion for tracking
    let state = match State::get().await {
        Ok(s) => s,
        Err(e) => {
            debug!("Failed to get state: {:?}", e);
            return Err(CommandError::from(e));
        }
    };

    let skin_name = state.skin_manager.get_skin_by_id(&id).await
        .map(|s| s.name)
        .unwrap_or_else(|| "unknown".to_string());

    let removed = match state.skin_manager.remove_skin(&id).await {
        Ok(r) => {
            if r {
                debug!("Successfully removed skin with ID: {}", id);

                let mut props = std::collections::HashMap::new();
                props.insert("skin_name".to_string(), serde_json::Value::String(skin_name));
                crate::commands::analytics_command::track_event("skin_deleted", props);
            } else {
                debug!("No skin found with ID: {}", id);
            }
            r
        }
        Err(e) => {
            debug!("Failed to remove skin: {:?}", e);
            return Err(CommandError::from(e));
        }
    };

    debug!("Command completed: remove_skin");
    Ok(removed)
}

/// Apply a skin from base64 data
#[tauri::command]
pub async fn apply_skin_from_base64(
    skin_name: String,
    base64_data: String,
    skin_variant: String,
) -> Result<(), CommandError> {
    debug!(
        "Command called: apply_skin_from_base64 for skin_name: {} variant: {}",
        skin_name, skin_variant
    );
    debug!("Base64 data length: {} characters", base64_data.len());

    // Validate skin variant
    if skin_variant != "classic" && skin_variant != "slim" {
        debug!("Invalid skin variant: {}", skin_variant);
        return Err(CommandError::from(AppError::Other(format!(
            "Invalid skin variant. Must be 'classic' or 'slim'"
        ))));
    }

    ensure_minecraft_skin(&base64_data)?;

    let (uuid, access_token) = active_skin_credentials().await?;
    if access_token.is_empty() {
        return Err(AppError::AccountError("Skin changes are not available for this account.".to_string()).into());
    }

    // Create a new API service instance
    let api_service = MinecraftApiService::new();

    debug!("Applying skin from base64 data via Minecraft API");
    // Apply the skin using base64 data
    match api_service
        .change_skin_from_base64(&access_token, &base64_data, &skin_variant)
        .await
    {
        Ok(skin_url) => {
            debug!("Successfully applied skin from base64 data");
            announce_skin_to_norisk(skin_url, &skin_variant);

            let mut props = std::collections::HashMap::new();
            props.insert("skin_name".to_string(), serde_json::Value::String(skin_name));
            props.insert("skin_variant".to_string(), serde_json::Value::String(skin_variant.clone()));
            props.insert("skin_type".to_string(), serde_json::Value::String(skin_variant.clone()));
            crate::commands::analytics_command::track_event("skin_selected", props);
        }
        Err(e) => {
            debug!("Failed to apply skin from base64 data: {:?}", e);
            return Err(CommandError::from(e));
        }
    }

    update_active_skin(&uuid, base64_data, skin_variant, "applied").await;

    debug!("Command completed: apply_skin_from_base64");
    Ok(())
}

/// Update skin properties (name and variant)
#[tauri::command]
pub async fn save_skin_image(id: String, path: PathBuf) -> Result<(), CommandError> {
    let state = State::get().await?;
    let skin = state
        .skin_manager
        .get_skin_by_id(&id)
        .await
        .ok_or_else(|| AppError::Other(format!("Skin with ID {} not found", id)))?;
    let image = BASE64
        .decode(&skin.base64_data)
        .map_err(|e| AppError::Other(format!("Skin image is damaged: {}", e)))?;
    tokio::fs::write(&path, image).await.map_err(AppError::Io)?;
    Ok(())
}

#[tauri::command]
pub async fn update_skin_properties(
    id: String,
    name: String,
    variant: String,
) -> Result<Option<MinecraftSkin>, CommandError> {
    debug!("Command called: update_skin_properties for ID: {}", id);
    debug!("New name: {}, New variant: {}", name, variant);

    // Validate skin variant
    if variant != "classic" && variant != "slim" {
        debug!("Invalid skin variant: {}", variant);
        return Err(CommandError::from(AppError::Other(format!(
            "Invalid skin variant. Must be 'classic' or 'slim'"
        ))));
    }

    let state = match State::get().await {
        Ok(s) => s,
        Err(e) => {
            debug!("Failed to get state: {:?}", e);
            return Err(CommandError::from(e));
        }
    };

    // Clone variant for tracking before it gets moved
    let variant_clone = variant.clone();

    let updated_skin = match state
        .skin_manager
        .update_skin_properties(&id, name, variant)
        .await
    {
        Ok(skin) => {
            if let Some(s) = &skin {
                debug!("Successfully updated skin properties for ID: {}", id);

                let mut props = std::collections::HashMap::new();
                props.insert("skin_name".to_string(), serde_json::Value::String(s.name.clone()));
                props.insert("skin_variant".to_string(), serde_json::Value::String(variant_clone.clone()));
                props.insert("skin_type".to_string(), serde_json::Value::String(variant_clone));
                props.insert("edit_type".to_string(), serde_json::Value::String("properties_updated".to_string()));
                crate::commands::analytics_command::track_event("skin_edited", props);
            } else {
                debug!("No skin found with ID: {}", id);
            }
            skin
        }
        Err(e) => {
            debug!("Failed to update skin properties: {:?}", e);
            return Err(CommandError::from(e));
        }
    };

    debug!("Command completed: update_skin_properties");
    Ok(updated_skin)
}

/// Pings a Minecraft server to get its status information.
#[tauri::command]
pub async fn ping_minecraft_server(
    address: String,
) -> Result<mc_utils::ServerPingInfo, CommandError> {
    info!(
        "Command called: ping_minecraft_server for address: {}",
        address
    );

    // Call the utility function
    // ping_server_status itself returns ServerPingInfo directly,
    // including potential errors within the struct.
    // It does not return a Result<> that needs mapping here.
    let ping_result = mc_utils::ping_server_status(&address).await;

    // No mapping needed as the function handles errors internally by returning them in the struct
    Ok(ping_result)
}

#[tauri::command]
pub async fn add_skin_locally(
    payload: AddLocalSkinCommandPayload,
) -> Result<MinecraftSkin, CommandError> {
    info!(
        "[CMD] add_skin_locally: TargetName='{}', TargetVariant='{}', SourceType={:?}",
        payload.target_skin_name, payload.target_skin_variant, payload.source
    );

    let mut final_skin_name = payload.target_skin_name.clone();
    let final_skin_variant = payload.target_skin_variant.clone();

    // Extract base64 data using the reusable function
    let base64_data = get_base64_from_skin_source(&payload.source).await?;

    // Handle special cases for Profile and FilePath sources where we need additional metadata
    match &payload.source {
        SkinSource::Profile(profile_data) => {
            // For profile sources, we need to extract the profile name
            // But we keep the user's chosen variant instead of overwriting it
            let api_service = MinecraftApiService::new();
            let profile = api_service
                .get_profile_by_name_or_uuid(&profile_data.query)
                .await?;

            let (_, _, profile_name) = extract_skin_info_from_profile(&profile)?;

            if final_skin_name.is_empty() {
                final_skin_name = profile_name;
            }
            // NOTE: We keep the user's chosen final_skin_variant
            // instead of overwriting it with source_variant
        }
        SkinSource::FilePath(filepath_data) => {
            // For file path sources, we need to extract the filename if no name is provided
            if final_skin_name.is_empty() {
                let mut corrected_path_string = filepath_data.path.clone();
                if cfg!(windows) {
                    // Example: /C:/Users/username -> C:/Users/username
                    if corrected_path_string.starts_with("/")
                        && corrected_path_string.len() > 2
                        && corrected_path_string.chars().nth(2) == Some(':')
                    {
                        corrected_path_string.remove(0);
                    }
                }
                let corrected_path = PathBuf::from(corrected_path_string);
                final_skin_name = corrected_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("skin_from_file")
                    .to_string();
            }
        }
        _ => {
            // For Url and Base64 sources, we don't need any special handling
        }
    }

    if final_skin_name.is_empty() {
        error!("[CMD] add_skin_locally: Final skin name is empty after processing source.");
        return Err(CommandError::from(AppError::InvalidInput(
            "Skin name cannot be empty. Please provide a name or ensure the source can provide one (e.g., profile name, filename).".to_string()
        )));
    }

    debug!(
        "[CMD] add_skin_locally: Attempting to save skin to local database. Name: '{}', Variant: '{}'",
        final_skin_name,
        final_skin_variant
    );
    let state = State::get().await?;

    let new_skin_id = Uuid::new_v4().to_string();
    let current_time = Utc::now();

    let skin_to_add = MinecraftSkin {
        id: new_skin_id,
        name: final_skin_name,
        base64_data,
        variant: final_skin_variant.to_string(),
        description: payload
            .description
            .unwrap_or_else(|| format!("Added on {}", current_time.format("%Y-%m-%d"))),
        added_at: current_time,
    };

    state.skin_manager.add_skin(skin_to_add.clone()).await?;
    info!(
        "[CMD] add_skin_locally: Successfully added skin '{}' (ID: {}) to local database.",
        skin_to_add.name, skin_to_add.id
    );

    // Track skin added event
    let (source_type, source_value) = match &payload.source {
        SkinSource::Profile(profile_data) => ("username", profile_data.query.clone()),
        SkinSource::Url(url_data) => ("url", url_data.url.clone()),
        SkinSource::FilePath(filepath_data) => ("file", filepath_data.path.clone()),
        SkinSource::Base64(_) => ("base64", "base64_content".to_string()),
    };

    let mut props = std::collections::HashMap::new();
    props.insert("skin_name".to_string(), serde_json::Value::String(skin_to_add.name.clone()));
    props.insert("skin_variant".to_string(), serde_json::Value::String(skin_to_add.variant.clone()));
    props.insert("skin_type".to_string(), serde_json::Value::String(skin_to_add.variant.clone()));
    props.insert("source".to_string(), serde_json::Value::String(source_type.to_string()));
    props.insert("source_type".to_string(), serde_json::Value::String(source_type.to_string()));
    props.insert("source_value".to_string(), serde_json::Value::String(source_value));
    crate::commands::analytics_command::track_event("skin_added", props);

    Ok(skin_to_add)
}

#[tauri::command]
pub async fn get_base64_from_skin_source_command(
    source: SkinSource,
) -> Result<String, CommandError> {
    debug!(
        "[CMD] get_base64_from_skin_source_command: Processing source type: {:?}",
        source
    );

    let base64_data = get_base64_from_skin_source(&source).await?;

    debug!(
        "[CMD] get_base64_from_skin_source_command: Successfully extracted base64 data ({} characters)",
        base64_data.len()
    );

    Ok(base64_data)
}

const FACE_REFRESH_TTL_SECS: u64 = 24 * 60 * 60;

fn write_face_avatar(
    path: &std::path::Path,
    base64_data: &str,
    overlay: bool,
    out_size: u32,
) -> Result<(), AppError> {
    let skin_bytes = BASE64.decode(base64_data)
        .map_err(|e| AppError::Other(format!("Failed to decode skin base64: {}", e)))?;
    let img = image::load_from_memory(&skin_bytes)
        .map_err(|e| AppError::Other(format!("Failed to decode skin PNG: {}", e)))?
        .to_rgba8();

    if img.width() < 48 || img.height() < 16 {
        return Err(AppError::Other(format!(
            "Skin image too small for face crop: {}x{}",
            img.width(),
            img.height()
        )));
    }

    let mut face = image::imageops::crop_imm(&img, 8, 8, 8, 8).to_image();
    if overlay {
        let hat = image::imageops::crop_imm(&img, 40, 8, 8, 8).to_image();
        image::imageops::overlay(&mut face, &hat, 0, 0);
    }

    let scaled = image::imageops::resize(
        &face,
        out_size,
        out_size,
        image::imageops::FilterType::Nearest,
    );

    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(scaled)
        .write_to(&mut buf, image::ImageFormat::Png)
        .map_err(|e| AppError::Other(format!("Failed to encode face avatar: {}", e)))?;

    atomic_write(path, &buf.into_inner())
        .map_err(|e| AppError::Other(format!("Failed to write face avatar: {}", e)))
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct PlayerSkin {
    pub base64: String,
    pub variant: SkinModelVariant,
}

async fn download_player_skin(uuid: &str) -> Result<PlayerSkin, CommandError> {
    let (base64, variant) = fetch_skin_base64_for_uuid(uuid).await?;
    Ok(PlayerSkin { base64, variant })
}

fn store_player_skin(path: &std::path::Path, skin: &PlayerSkin) {
    if let Ok(json) = serde_json::to_vec(skin) {
        let _ = atomic_write(path, &json);
    }
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_player_skin(player_id: Uuid) -> Result<PlayerSkin, CommandError> {
    use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};

    let uuid = player_id;
    let norm = normalize_uuid(&uuid.to_string());
    let state = State::get().await?;

    if let Some(active) = state.active_skin_manager.get(&norm).await {
        let variant = if active.variant == "slim" { SkinModelVariant::Slim } else { SkinModelVariant::Classic };
        return Ok(PlayerSkin { base64: active.base64_data, variant });
    }

    let cache_dir = LAUNCHER_DIRECTORY.meta_dir().join("skin_cache");
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| AppError::Other(format!("Failed to create skin cache dir: {}", e)))?;
    let path = cache_dir.join(format!("{}.json", norm));

    let cached = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<PlayerSkin>(&bytes).ok());
    if let Some(skin) = cached {
        let stale = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map_or(true, |age| age.as_secs() >= FACE_REFRESH_TTL_SECS);
        if stale {
            tokio::spawn(async move {
                if let Ok(fresh) = download_player_skin(&norm).await {
                    store_player_skin(&path, &fresh);
                }
            });
        }
        return Ok(skin);
    }

    let skin = download_player_skin(&norm).await?;
    store_player_skin(&path, &skin);
    Ok(skin)
}

#[tauri::command]
pub async fn get_face_avatar(
    uuid: String,
    size: Option<u32>,
    overlay: Option<bool>,
) -> Result<PathBuf, CommandError> {
    use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
    use crate::utils::hash_utils::calculate_sha1_from_bytes;

    let overlay = overlay.unwrap_or(true);
    let out_size = size.unwrap_or(64).max(8);
    let norm = normalize_uuid(&uuid);

    let state = State::get().await?;

    let cache_dir = LAUNCHER_DIRECTORY.meta_dir().join("face_cache");
    if !cache_dir.exists() {
        std::fs::create_dir_all(&cache_dir)
            .map_err(|e| AppError::Other(format!("Failed to create face cache dir: {}", e)))?;
    }

    let active_id = state
        .minecraft_account_manager_v2
        .get_active_account()
        .await
        .ok()
        .flatten()
        .map(|a| normalize_uuid(&a.id.to_string()));
    let is_self = active_id.as_deref() == Some(norm.as_str());

    if is_self {
        if let Some(active) = state.active_skin_manager.get(&norm).await {
            let hash = calculate_sha1_from_bytes(active.base64_data.as_bytes());
            let short_hash = &hash[0..std::cmp::min(8, hash.len())];
            let path = cache_dir.join(format!(
                "{}_{}_{}_{}.png",
                norm, short_hash, out_size, overlay
            ));
            if !path.exists() {
                write_face_avatar(&path, &active.base64_data, overlay, out_size)?;
            }
            return Ok(path);
        }
    }

    let path = cache_dir.join(format!("{}_{}_{}.png", norm, out_size, overlay));
    if path.exists() {
        let stale = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .map_or(true, |age| age.as_secs() >= FACE_REFRESH_TTL_SECS);
        if stale {
            let refresh_uuid = norm.clone();
            let refresh_path = path.clone();
            tokio::spawn(async move {
                if let Ok((base64, _)) = fetch_skin_base64_for_uuid(&refresh_uuid).await {
                    let _ = write_face_avatar(&refresh_path, &base64, overlay, out_size);
                }
            });
        }
        return Ok(path);
    }

    let (base64, _) = fetch_skin_base64_for_uuid(&norm).await?;
    write_face_avatar(&path, &base64, overlay, out_size)?;
    debug!("Command completed: get_face_avatar, path: {:?}", path);
    Ok(path)
}
