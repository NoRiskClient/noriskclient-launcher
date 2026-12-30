use crate::error::{AppError, Result};
use crate::utils::mod_icon::MOD_METADATA_FILES;
use crate::utils::world_archive::LEVEL_FILE;
use async_zip::tokio::read::seek::ZipFileReader;
use log::debug;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::BufReader;

const LITEMATICA_FOLDER: &str = "schematics";
const LEGACY_FORGE_METADATA: &str = "mcmod.info";
const WORLDEDIT_FOLDER: &str = "config/worldedit/schematics";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DroppedKind {
    Modpack,
    Mod,
    ResourcePack,
    ShaderPack,
    DataPack,
    ResourceAndDataPack,
    World,
    Schematic,
    Unknown,
}

pub async fn detect(path: &Path) -> DroppedKind {
    if path.join(LEVEL_FILE).is_file() {
        return DroppedKind::World;
    }
    let name = lowercase_name(path);
    let name = name.strip_suffix(".disabled").unwrap_or(&name);
    if name.ends_with(".jar") {
        return DroppedKind::Mod;
    }
    if name.ends_with(".mrpack") || name.ends_with(".noriskpack") {
        return DroppedKind::Modpack;
    }
    if schematic_folder(path).is_some() {
        return DroppedKind::Schematic;
    }
    if !name.ends_with(".zip") {
        return DroppedKind::Unknown;
    }
    match archive_entries(path).await {
        Ok(entries) => classify_archive(&entries),
        Err(e) => {
            debug!("Cannot look into dropped file {}: {}", path.display(), e);
            DroppedKind::Unknown
        }
    }
}

pub async fn copy_schematics(instance: &Path, sources: &[PathBuf]) -> Result<()> {
    for source in sources {
        let (Some(folder), Some(file_name)) = (schematic_folder(source), source.file_name()) else {
            return Err(AppError::InvalidInput(format!(
                "{} is not a schematic",
                source.display()
            )));
        };
        let folder = instance.join(folder);
        let target = folder.join(file_name);
        if target.exists() {
            return Err(AppError::InvalidInput(format!(
                "{} already exists",
                target.display()
            )));
        }
        fs::create_dir_all(&folder).await.map_err(AppError::Io)?;
        fs::copy(source, &target).await.map_err(AppError::Io)?;
    }
    Ok(())
}

fn lowercase_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn schematic_folder(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_lowercase().as_str() {
        "litematic" => Some(LITEMATICA_FOLDER),
        "schem" | "schematic" => Some(WORLDEDIT_FOLDER),
        _ => None,
    }
}

async fn archive_entries(path: &Path) -> Result<Vec<String>> {
    let file = fs::File::open(path).await.map_err(AppError::Io)?;
    let zip = ZipFileReader::with_tokio(BufReader::new(file))
        .await
        .map_err(|e| AppError::ArchiveReadError(e.to_string()))?;
    Ok(zip
        .file()
        .entries()
        .iter()
        .filter_map(|entry| entry.filename().as_str().ok())
        .map(|name| name.replace('\\', "/"))
        .collect())
}

fn classify_archive(entries: &[String]) -> DroppedKind {
    let has_file = |name: &str| entries.iter().any(|entry| entry == name);
    let has_folder = |name: &str| {
        entries
            .iter()
            .any(|entry| entry.split_once('/').is_some_and(|(root, _)| root == name))
    };

    if MOD_METADATA_FILES.into_iter().any(has_file) || has_file(LEGACY_FORGE_METADATA) {
        return DroppedKind::Mod;
    }
    if has_file("pack.mcmeta") {
        return match (has_folder("assets"), has_folder("data")) {
            (true, true) => DroppedKind::ResourceAndDataPack,
            (false, true) => DroppedKind::DataPack,
            _ => DroppedKind::ResourcePack,
        };
    }
    if has_file("modrinth.index.json") || has_file("manifest.json") {
        return DroppedKind::Modpack;
    }
    if entries.iter().any(|entry| Path::new(entry).ends_with(LEVEL_FILE)) {
        return DroppedKind::World;
    }
    if entries.iter().any(|entry| is_in_shaders_folder(entry)) {
        return DroppedKind::ShaderPack;
    }
    DroppedKind::Unknown
}

fn is_in_shaders_folder(entry: &str) -> bool {
    entry
        .rsplit_once('/')
        .is_some_and(|(folders, _)| folders.split('/').take(2).any(|folder| folder == "shaders"))
}
