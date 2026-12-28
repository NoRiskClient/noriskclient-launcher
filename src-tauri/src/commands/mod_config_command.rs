use std::path::PathBuf;

use uuid::Uuid;

use crate::commands::profile_command::profile_directory;
use crate::error::{AppError, CommandError, Result};
use crate::utils::mod_config;

async fn in_config_dir<T: Send + 'static>(
    profile_id: Uuid,
    work: impl FnOnce(PathBuf) -> Result<T> + Send + 'static,
) -> std::result::Result<T, CommandError> {
    let config_dir = profile_directory(profile_id).await?.join("config");
    let result = tokio::task::spawn_blocking(move || work(config_dir))
        .await
        .map_err(|e| AppError::Other(format!("Settings file task failed: {e}")))?;
    Ok(result?)
}

#[tauri::command]
pub async fn list_mod_config_files(profile_id: Uuid, mod_path: PathBuf) -> std::result::Result<Vec<String>, CommandError> {
    in_config_dir(profile_id, move |config_dir| {
        mod_config::list_config_files(&config_dir, &mod_config::read_mod_ids(&mod_path)?)
    })
    .await
}

#[tauri::command]
pub async fn read_mod_config_file(profile_id: Uuid, file: String) -> std::result::Result<String, CommandError> {
    in_config_dir(profile_id, move |config_dir| mod_config::read_config_file(&config_dir, &file)).await
}

#[tauri::command]
pub async fn write_mod_config_file(
    profile_id: Uuid,
    file: String,
    previous: String,
    content: String,
) -> std::result::Result<(), CommandError> {
    in_config_dir(profile_id, move |config_dir| {
        mod_config::write_config_file(&config_dir, &file, &previous, &content)
    })
    .await
}
