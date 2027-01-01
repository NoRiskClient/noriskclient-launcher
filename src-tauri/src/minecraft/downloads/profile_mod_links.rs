use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::Result;
use crate::minecraft::downloads::mod_resolver::TargetMod;
use log::warn;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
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
    let sources: Vec<PathBuf> = target_mods.iter().map(|target| target.cache_path.clone()).collect();
    let (cache_dir, links_dir) = (cache_dir.to_path_buf(), links_dir.to_path_buf());
    let paths = tokio::task::spawn_blocking(move || link_all(sources, &cache_dir, &links_dir)).await??;
    Ok(paths)
}

fn link_all(sources: Vec<PathBuf>, cache_dir: &Path, links_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let wanted: HashSet<&OsStr> = sources.iter().filter_map(|source| cached_name(source, cache_dir)).collect();
    let links_dir = folder_without_other_links(links_dir, &wanted)?;
    Ok(sources
        .iter()
        .map(|source| match cached_name(source, cache_dir) {
            Some(name) => link_or_source(source, links_dir.join(name)),
            None => source.clone(),
        })
        .collect())
}

fn folder_without_other_links(links_dir: &Path, wanted: &HashSet<&OsStr>) -> std::io::Result<PathBuf> {
    let mut folder = links_dir.to_path_buf();
    let mut spare = 1;
    loop {
        fs::create_dir_all(&folder)?;
        if remove_links(&folder, |name| !wanted.contains(name))? {
            return Ok(folder);
        }
        spare += 1;
        folder = PathBuf::from(format!("{}_{spare}", links_dir.display()));
    }
}

pub async fn remove_links_without_mod(links_root: &Path, cache_dir: &Path) -> Result<()> {
    let (links_root, cache_dir) = (links_root.to_path_buf(), cache_dir.to_path_buf());
    tokio::task::spawn_blocking(move || remove_unused_links(&links_root, &cache_dir)).await??;
    Ok(())
}

fn remove_unused_links(links_root: &Path, cache_dir: &Path) -> std::io::Result<()> {
    let Ok(profiles) = fs::read_dir(links_root) else {
        return Ok(());
    };
    for profile in profiles {
        let links_dir = profile?.path();
        if !links_dir.is_dir() {
            continue;
        }
        remove_links(&links_dir, |name| !cache_dir.join(name).exists())?;
        if !has_mods(&links_dir)? {
            fs::remove_dir_all(&links_dir)?;
        }
    }
    Ok(())
}

fn has_mods(links_dir: &Path) -> std::io::Result<bool> {
    Ok(fs::read_dir(links_dir)?.flatten().any(|entry| is_mod(&entry.file_name())))
}

fn is_mod(name: &OsStr) -> bool {
    Path::new(name).extension().is_some_and(|extension| extension == "jar")
}

fn cached_name<'a>(path: &'a Path, cache_dir: &Path) -> Option<&'a OsStr> {
    path.file_name().filter(|_| path.parent() == Some(cache_dir))
}

fn remove_links(links_dir: &Path, is_outdated: impl Fn(&OsStr) -> bool) -> std::io::Result<bool> {
    let mut all_removed = true;
    for link in fs::read_dir(links_dir)? {
        let link = link?;
        let name = link.file_name();
        if !is_mod(&name) || !is_outdated(&name) {
            continue;
        }
        if let Err(e) = fs::remove_file(link.path()) {
            warn!("Could not remove old mod link {}: {}", link.path().display(), e);
            all_removed = false;
        }
    }
    Ok(all_removed)
}

fn link_or_source(source: &Path, link: PathBuf) -> PathBuf {
    match refresh_link(source, &link) {
        Ok(()) => link,
        Err(e) => {
            warn!("Could not link {}, loading it from the mod cache: {}", source.display(), e);
            source.to_path_buf()
        }
    }
}

fn refresh_link(source: &Path, link: &Path) -> std::io::Result<()> {
    if let Ok(linked) = fs::metadata(link) {
        let cached = fs::metadata(source)?;
        if linked.len() == cached.len() && linked.modified()? == cached.modified()? {
            return Ok(());
        }
        fs::remove_file(link)?;
    }
    fs::hard_link(source, link)
}
