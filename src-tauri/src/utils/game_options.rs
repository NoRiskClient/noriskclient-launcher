use crate::error::{AppError, Result};
use crate::sync::handlers::options_merge::SharedOptions;
use crate::sync::model::MergeFormat;
use crate::sync::options_format::{separator_for, OptionsDocument};
use crate::sync::subscribers::canonical_of;
use crate::utils::backup_utils::{safe_write_with_backup, BackupConfig};
use crate::utils::file_utils::write_atomic;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tokio::fs;

pub const OPTIONS_FILE: &str = "options.txt";
const VERSION_KEY: &str = "version";

static OPTIONS_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOption {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameOptionsUsage {
    pub in_use: bool,
    pub shared_with: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum GameOptionsError {
    #[error("The option '{0}' cannot be edited")]
    ReadOnly(String),
    #[error("The option '{0}' is not in options.txt")]
    UnknownKey(String),
    #[error("The value of '{0}' contains a line break")]
    LineBreak(String),
    #[error("options.txt cannot be edited while Minecraft is using it")]
    InUse,
}

fn parse(text: &str) -> OptionsDocument {
    OptionsDocument::parse(text, separator_for(MergeFormat::MinecraftOptions))
}

pub fn parse_options(text: &str) -> Vec<GameOption> {
    parse(text)
        .pairs()
        .into_iter()
        .map(|(key, value)| GameOption { key, value })
        .collect()
}

pub fn apply_option_edits(
    text: &str,
    edits: &[GameOption],
) -> std::result::Result<Option<String>, GameOptionsError> {
    let mut document = parse(text);
    let mut changed = false;
    for GameOption { key, value } in edits {
        if key == VERSION_KEY {
            return Err(GameOptionsError::ReadOnly(key.clone()));
        }
        if value.contains(['\n', '\r']) {
            return Err(GameOptionsError::LineBreak(key.clone()));
        }
        let current = document
            .get(key)
            .ok_or_else(|| GameOptionsError::UnknownKey(key.clone()))?;
        if current != value {
            document.set(key, value);
            changed = true;
        }
    }
    Ok(changed.then(|| document.render()))
}

async fn options_path(instance: &Path) -> PathBuf {
    canonical_of(&instance.join(OPTIONS_FILE)).await
}

async fn merge_shared(text: &str, path: &Path, shared: Option<&SharedOptions>) -> Option<String> {
    let shared = shared?;
    let mut document = parse(text);
    let changed = shared.merge_newer(&mut document, path).await;
    changed.then(|| document.render())
}

pub async fn read_options(
    instance: &Path,
    shared: Option<&SharedOptions>,
) -> Result<Option<Vec<GameOption>>> {
    let path = instance.join(OPTIONS_FILE);
    let text = match fs::read_to_string(&path).await {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(AppError::Io(e)),
    };
    let merged = merge_shared(&text, &path, shared).await;
    Ok(Some(parse_options(&merged.unwrap_or(text))))
}

pub async fn is_in_use(instance: &Path, active_instances: &[PathBuf]) -> bool {
    let path = options_path(instance).await;
    for active in active_instances {
        if options_path(active).await == path {
            return true;
        }
    }
    false
}

pub async fn profiles_sharing(instance: &Path, others: Vec<(String, PathBuf)>) -> Vec<String> {
    let path = options_path(instance).await;
    let mut names = Vec::new();
    for (name, other) in others {
        if options_path(&other).await == path {
            names.push(name);
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub async fn edit_options(
    instance: &Path,
    edits: &[GameOption],
    active_instances: &[PathBuf],
    shared: Option<&SharedOptions>,
) -> Result<()> {
    if is_in_use(instance, active_instances).await {
        return Err(AppError::Other(GameOptionsError::InUse.to_string()));
    }
    let _guard = OPTIONS_LOCK.lock().await;
    let path = instance.join(OPTIONS_FILE);
    let target = fs::canonicalize(&path).await?;
    let text = fs::read_to_string(&target).await?;
    let merged = merge_shared(&text, &path, shared).await;
    let updated = apply_option_edits(merged.as_deref().unwrap_or(&text), edits)
        .map_err(|e| AppError::Other(e.to_string()))?;
    let Some(updated) = updated else {
        return Ok(());
    };
    if merged.is_some() {
        safe_write_with_backup(&target, updated, Some("sync"), &BackupConfig::default()).await
    } else {
        write_atomic(&target, updated).await
    }
}
