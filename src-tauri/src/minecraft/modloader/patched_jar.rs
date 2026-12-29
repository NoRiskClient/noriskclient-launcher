use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::Result;
use crate::minecraft::dto::forge_install_profile::{ForgeDataEntry, ForgeProcessor};
use crate::minecraft::launch::forge_patcher::unquoted;
use crate::utils::download_utils::DownloadUtils;
use crate::utils::hash_utils::calculate_sha1_from_file;
use crate::utils::mod_cache_cleanup::is_damaged_jar;
use crate::utils::verified_files;
use log::{info, warn};
use std::collections::HashMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tokio::fs;

const JARS_THE_GAME_LOADS: [&str; 3] = ["PATCHED", "MC_SRG", "MC_EXTRA"];

pub fn declared_patched_client_jar(declared: &str) -> Option<PathBuf> {
    let coordinate = declared.trim().strip_prefix('[')?.strip_suffix(']')?;

    let mut parts = coordinate.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let file_name = match parts.next() {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.jar"),
        None => format!("{artifact}-{version}.jar"),
    };

    Some(group.split('.').chain([artifact, version, file_name.as_str()]).collect())
}

pub fn patched_client_jar(declared: Option<&str>) -> Option<PathBuf> {
    declared
        .and_then(declared_patched_client_jar)
        .map(|jar| LAUNCHER_DIRECTORY.libraries_dir().join(jar))
}

#[derive(Debug, PartialEq, Eq)]
pub struct BuiltJar {
    pub path: PathBuf,
    pub sha1: Option<String>,
}

pub fn built_jars(
    data: &HashMap<String, ForgeDataEntry>,
    processors: &[ForgeProcessor],
    libraries_dir: &Path,
) -> Vec<BuiltJar> {
    JARS_THE_GAME_LOADS
        .iter()
        .filter_map(|key| {
            let jar = declared_patched_client_jar(&data.get(*key)?.client)?;
            Some(BuiltJar {
                path: libraries_dir.join(jar),
                sha1: declared_sha1(data, processors, key).map(str::to_owned),
            })
        })
        .collect()
}

fn declared_sha1<'a>(
    data: &'a HashMap<String, ForgeDataEntry>,
    processors: &'a [ForgeProcessor],
    jar_key: &str,
) -> Option<&'a str> {
    let output = format!("{{{jar_key}}}");
    let declared = processors
        .iter()
        .filter_map(|processor| processor.outputs.as_ref())
        .find_map(|outputs| outputs.get(&output))?;

    let sha1 = match declared.strip_prefix('{').and_then(|key| key.strip_suffix('}')) {
        Some(key) => data.get(key)?.client.as_str(),
        None => declared.as_str(),
    };
    Some(unquoted(sha1))
}

pub async fn processors_needed(jars: &[BuiltJar], loader: &str) -> bool {
    if jars.is_empty() {
        return true;
    }
    for jar in jars {
        let path = jar.path.display();
        if !DownloadUtils::is_zip_file_complete(&jar.path).await {
            info!("Minecraft jar built by {loader} is missing, running processors: {path}");
            return true;
        }
        if !is_intact(jar).await {
            warn!("Minecraft jar built by {loader} is damaged, running processors again: {path}");
            return true;
        }
    }
    info!("All {} Minecraft jars built by {loader} found", jars.len());
    false
}

async fn is_intact(jar: &BuiltJar) -> bool {
    if verified_files::is_verified(&jar.path, None).await {
        return true;
    }
    let intact = match &jar.sha1 {
        Some(expected) => calculate_sha1_from_file(&jar.path)
            .await
            .is_ok_and(|actual| actual.eq_ignore_ascii_case(expected)),
        None => !is_damaged_jar(&jar.path).await,
    };
    if intact {
        verified_files::mark_verified(&jar.path, jar.sha1.as_deref()).await;
    }
    intact
}

pub async fn remember_built(jars: &[BuiltJar]) {
    for jar in jars {
        verified_files::mark_verified(&jar.path, None).await;
    }
}

pub async fn remove_built_jars(libraries_dir: &Path, minecraft_version: &str) -> Result<()> {
    let built = libraries_dir.join("net").join("minecraft").join("client");
    let with_mappings = format!("{minecraft_version}-");
    let mut folders = match fs::read_dir(&built).await {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        folders => folders?,
    };
    while let Some(folder) = folders.next_entry().await? {
        let name = folder.file_name();
        let name = name.to_string_lossy();
        if name == minecraft_version || name.starts_with(&with_mappings) {
            fs::remove_dir_all(folder.path()).await?;
            info!("Removed the Minecraft jars built for {name}, the next start builds them again");
        }
    }
    Ok(())
}
