use super::mod_resolver::TargetMod;
use crate::error::Result;
use log::{info, warn};
use std::io::ErrorKind;
use std::path::Path;
use tokio::fs;

const LIST_FILE: &str = ".nrc-copied-mods";

pub async fn copy(mods: &[TargetMod], mods_dir: &Path) -> Result<()> {
    fs::create_dir_all(mods_dir).await?;

    let list_file = mods_dir.join(LIST_FILE);
    let mut copied: Vec<String> = fs::read_to_string(&list_file)
        .await
        .map(|list| list.lines().map(str::to_string).collect())
        .unwrap_or_default();
    for entry in mods {
        let target = mods_dir.join(&entry.filename);
        if fs::try_exists(&target).await? {
            info!("{} is there already", target.display());
            continue;
        }
        copied.push(entry.filename.clone());
        fs::write(&list_file, copied.join("\n")).await?;
        fs::copy(&entry.cache_path, &target).await?;
    }

    info!("{} copied mod(s) in {}", copied.len(), mods_dir.display());
    Ok(())
}

pub async fn remove(mods_dir: &Path) {
    let list_file = mods_dir.join(LIST_FILE);
    let Ok(list) = fs::read_to_string(&list_file).await else {
        return;
    };

    let mut left = Vec::new();
    for name in list.lines().filter(|name| is_plain_file_name(name)) {
        let path = mods_dir.join(name);
        if path.is_file() && fs::remove_file(&path).await.is_err() {
            warn!("Could not remove the copied mod {}", path.display());
            left.push(name);
        }
    }

    let updated = if left.is_empty() {
        fs::remove_file(&list_file).await
    } else {
        fs::write(&list_file, left.join("\n")).await
    };
    if let Err(e) = updated {
        warn!("Could not update {}: {}", list_file.display(), e);
    }
}

pub async fn forget(mods_dir: &Path) -> Result<()> {
    match fs::remove_file(mods_dir.join(LIST_FILE)).await {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn is_plain_file_name(name: &str) -> bool {
    !name.is_empty() && Path::new(name).file_name().is_some_and(|file| file == name)
}
