use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::Result;
use crate::minecraft::downloads::mod_resolver::TargetMod;
use log::warn;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

pub fn profile_links_root() -> PathBuf {
    LAUNCHER_DIRECTORY.meta_dir().join("runtime").join("profile_mods")
}

pub fn profile_links_dir(profile_id: Uuid, minecraft_version: &str) -> PathBuf {
    profile_links_root().join(format!("{}_{}", profile_id, minecraft_version))
}

pub async fn link_cached_mods(
    target_mods: &[TargetMod],
    cache_dir: &Path,
    links_dir: &Path,
) -> Result<Vec<PathBuf>> {
    fs::create_dir_all(links_dir).await?;
    let wanted: HashSet<&OsStr> = target_mods
        .iter()
        .filter_map(|target| cached_name(&target.cache_path, cache_dir))
        .collect();
    remove_links(links_dir, |name| !wanted.contains(name)).await?;

    let mut paths = Vec::with_capacity(target_mods.len());
    for target in target_mods {
        let source = &target.cache_path;
        let path = match cached_name(source, cache_dir) {
            Some(name) => link_or_source(source, links_dir.join(name)).await,
            None => source.clone(),
        };
        paths.push(path);
    }
    Ok(paths)
}

pub async fn remove_links_without_mod(links_root: &Path, cache_dir: &Path) -> Result<()> {
    let Ok(mut profiles) = fs::read_dir(links_root).await else {
        return Ok(());
    };
    while let Some(profile) = profiles.next_entry().await? {
        let links_dir = profile.path();
        if !links_dir.is_dir() {
            continue;
        }
        remove_links(&links_dir, |name| !cache_dir.join(name).exists()).await?;
        let _ = fs::remove_dir(&links_dir).await;
    }
    Ok(())
}

fn cached_name<'a>(path: &'a Path, cache_dir: &Path) -> Option<&'a OsStr> {
    path.file_name().filter(|_| path.parent() == Some(cache_dir))
}

async fn remove_links(links_dir: &Path, is_outdated: impl Fn(&OsStr) -> bool) -> Result<()> {
    let mut links = fs::read_dir(links_dir).await?;
    while let Some(link) = links.next_entry().await? {
        if !is_outdated(&link.file_name()) {
            continue;
        }
        if let Err(e) = fs::remove_file(link.path()).await {
            warn!("Could not remove old mod link {}: {}", link.path().display(), e);
        }
    }
    Ok(())
}

async fn link_or_source(source: &Path, link: PathBuf) -> PathBuf {
    match refresh_link(source, &link).await {
        Ok(()) => link,
        Err(e) => {
            warn!("Could not link {}, loading it from the mod cache: {}", source.display(), e);
            source.to_path_buf()
        }
    }
}

async fn refresh_link(source: &Path, link: &Path) -> std::io::Result<()> {
    if let Ok(linked) = fs::metadata(link).await {
        let cached = fs::metadata(source).await?;
        if linked.len() == cached.len() && linked.modified()? == cached.modified()? {
            return Ok(());
        }
        fs::remove_file(link).await?;
    }
    fs::hard_link(source, link).await
}
