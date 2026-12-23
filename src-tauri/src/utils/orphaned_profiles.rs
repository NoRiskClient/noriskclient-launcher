use crate::error::Result;
use crate::minecraft::downloads::copied_mods;
use crate::state::profile_state::ModLoader;
use crate::support::files::read_head_lossy;
use crate::utils::mc_utils::world_version_name;
use chrono::{DateTime, Utc};
use log::warn;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const GROUPS_FOLDER: &str = "groups";
const SHARED_FOLDERS: [&str; 2] = [GROUPS_FOLDER, "noriskclient"];
const LOG_HEAD_BYTES: u64 = 256 * 1024;

static FABRIC_LIKE_LOG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"Loading Minecraft (\S+) with (Fabric|Quilt) Loader").unwrap());
static MOD_LAUNCHER_LOG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"ModLauncher running: args .*--fml\.mcVersion, ([^,\s\]]+).*").unwrap());
static OLD_FORGE_LOG: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"Forge Mod Loader version \S+ for Minecraft (\S+) loading").unwrap());
static MANAGED_MODS_FOLDER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^nrc-(.+)-(fabric|forge|neoforge)(?:-[0-9a-f]{4})?$").unwrap());

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanedProfile {
    pub folder: String,
    pub name: String,
    pub game_version: Option<String>,
    pub loader: Option<ModLoader>,
    pub last_played: Option<DateTime<Utc>>,
}

pub async fn find(profiles_dir: PathBuf, known: Vec<PathBuf>) -> Result<Vec<OrphanedProfile>> {
    Ok(tokio::task::spawn_blocking(move || find_blocking(&profiles_dir, &known)).await?)
}

fn find_blocking(profiles_dir: &Path, known: &[PathBuf]) -> Vec<OrphanedProfile> {
    let known: Vec<PathBuf> = known.iter().map(|path| comparable(path)).collect();
    let own = subfolders(profiles_dir)
        .into_iter()
        .filter(|(name, _)| !SHARED_FOLDERS.iter().any(|shared| name.eq_ignore_ascii_case(shared)))
        .map(|(name, path)| (name.clone(), name, path));
    let grouped = subfolders(&profiles_dir.join(GROUPS_FOLDER))
        .into_iter()
        .map(|(name, path)| (format!("{GROUPS_FOLDER}/{name}"), name, path));

    let mut orphans: Vec<OrphanedProfile> = own
        .chain(grouped)
        .filter(|(_, _, path)| {
            let path = comparable(path);
            !known.iter().any(|used| used.starts_with(&path))
        })
        .filter(|(_, _, path)| !is_empty(path))
        .map(|(folder, name, path)| describe(folder, name, &path))
        .collect();
    orphans.sort_by_key(|orphan| orphan.name.to_lowercase());
    orphans
}

fn comparable(path: &Path) -> PathBuf {
    if cfg!(any(windows, target_os = "macos")) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path.to_path_buf()
    }
}

fn subfolders(dir: &Path) -> Vec<(String, PathBuf)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .filter(|(name, path)| !name.starts_with('.') && path.is_dir())
        .collect()
}

fn is_empty(dir: &Path) -> bool {
    std::fs::read_dir(dir).map_or(true, |mut entries| entries.next().is_none())
}

fn describe(folder: String, name: String, path: &Path) -> OrphanedProfile {
    let log = path.join("logs").join("latest.log");
    let (game_version, loader) = read_head_lossy(&log, LOG_HEAD_BYTES)
        .and_then(|text| version_from_log(&text))
        .or_else(|| version_from_mods_folder(&path.join("mods")))
        .map(|(version, loader)| (Some(version), Some(loader)))
        .unwrap_or_else(|| (version_from_worlds(&path.join("saves")), None));

    OrphanedProfile {
        folder,
        name,
        game_version,
        loader,
        last_played: modified(&log).map(DateTime::from),
    }
}

pub fn version_from_log(log: &str) -> Option<(String, ModLoader)> {
    if let Some(found) = FABRIC_LIKE_LOG.captures(log) {
        let loader = if &found[2] == "Quilt" { ModLoader::Quilt } else { ModLoader::Fabric };
        return Some((found[1].to_string(), loader));
    }
    if let Some(found) = MOD_LAUNCHER_LOG.captures(log) {
        let loader = if found[0].to_lowercase().contains("neoforge") {
            ModLoader::NeoForge
        } else {
            ModLoader::Forge
        };
        return Some((found[1].to_string(), loader));
    }
    let found = OLD_FORGE_LOG.captures(log)?;
    Some((found[1].to_string(), ModLoader::Forge))
}

fn version_from_mods_folder(mods_dir: &Path) -> Option<(String, ModLoader)> {
    let (newest, _) = subfolders(mods_dir)
        .into_iter()
        .filter(|(name, _)| MANAGED_MODS_FOLDER.is_match(name))
        .max_by_key(|(_, path)| modified(path))?;
    let found = MANAGED_MODS_FOLDER.captures(&newest)?;
    Some((found[1].to_string(), ModLoader::from_str(&found[2]).ok()?))
}

fn version_from_worlds(saves_dir: &Path) -> Option<String> {
    let mut worlds: Vec<PathBuf> = subfolders(saves_dir)
        .into_iter()
        .map(|(_, path)| path.join("level.dat"))
        .filter(|level| level.is_file())
        .collect();
    worlds.sort_by_key(|level| std::cmp::Reverse(modified(level)));
    worlds.iter().find_map(|level| world_version_name(level))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|meta| meta.modified()).ok()
}

pub async fn keep_installed_mods(instance: &Path, loader: ModLoader) -> Result<()> {
    let mods_dir = instance.join("mods");
    copied_mods::forget(&mods_dir).await?;
    if loader == ModLoader::Quilt {
        move_to_custom_mods(&mods_dir, &instance.join("custom_mods")).await?;
    }
    Ok(())
}

async fn move_to_custom_mods(mods_dir: &Path, custom_dir: &Path) -> Result<()> {
    let Ok(mut entries) = tokio::fs::read_dir(mods_dir).await else {
        return Ok(());
    };
    tokio::fs::create_dir_all(custom_dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let is_mod = name.ends_with(".jar") || name.ends_with(".jar.disabled");
        if !is_mod || !entry.path().is_file() {
            continue;
        }
        let target = custom_dir.join(entry.file_name());
        if tokio::fs::try_exists(&target).await? {
            warn!("{} is there already", target.display());
            continue;
        }
        tokio::fs::rename(entry.path(), target).await?;
    }
    Ok(())
}
