use crate::error::{AppError, Result};
use crate::sync::model::MergeFormat;
use crate::sync::options_format::{separator_for, OptionsDocument};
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
        match document.get(key) {
            None => return Err(GameOptionsError::UnknownKey(key.clone())),
            Some(current) if current == value => {}
            Some(_) => {
                document.set(key, value);
                changed = true;
            }
        }
    }
    Ok(changed.then(|| document.render()))
}

pub async fn read_options(path: &Path) -> Result<Option<Vec<GameOption>>> {
    match fs::read_to_string(path).await {
        Ok(text) => Ok(Some(parse_options(&text))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AppError::Io(e)),
    }
}

async fn resolve(path: PathBuf) -> PathBuf {
    fs::canonicalize(&path).await.unwrap_or(path)
}

pub async fn is_in_use(path: &Path, active_instances: &[PathBuf]) -> bool {
    let target = resolve(path.to_path_buf()).await;
    for instance in active_instances {
        if resolve(instance.join(OPTIONS_FILE)).await == target {
            return true;
        }
    }
    false
}

pub async fn profiles_sharing(path: &Path, others: Vec<(String, PathBuf)>) -> Vec<String> {
    let mut names = Vec::new();
    for (name, instance) in others {
        if is_in_use(path, &[instance]).await {
            names.push(name);
        }
    }
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub async fn edit_options(
    path: &Path,
    edits: &[GameOption],
    active_instances: &[PathBuf],
) -> Result<()> {
    if is_in_use(path, active_instances).await {
        return Err(AppError::Other(GameOptionsError::InUse.to_string()));
    }
    let _guard = OPTIONS_LOCK.lock().await;
    let target = fs::canonicalize(path).await?;
    let text = fs::read_to_string(&target).await?;
    let updated =
        apply_option_edits(&text, edits).map_err(|e| AppError::Other(e.to_string()))?;
    if let Some(updated) = updated {
        write_atomic(&target, updated).await?;
    }
    Ok(())
}
