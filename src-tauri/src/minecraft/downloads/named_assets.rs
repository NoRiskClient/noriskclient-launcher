use crate::error::{AppError, Result};
use crate::minecraft::dto::piston_meta::{AssetIndexContent, AssetObject};
use crate::utils::import_safety::safe_relative_path;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const RESOURCES_DIR: &str = "resources";

type PlaceFile = fn(&Path, &Path) -> io::Result<()>;

pub async fn place_named_assets(
    index: AssetIndexContent,
    index_id: &str,
    assets_path: &Path,
    game_directory: &Path,
) -> Result<PathBuf> {
    let (target, place): (PathBuf, PlaceFile) = if index.map_to_resources {
        (game_directory.join(RESOURCES_DIR), copy)
    } else if index.is_virtual {
        (assets_path.join("virtual").join(index_id), link_or_copy)
    } else {
        return Ok(assets_path.to_path_buf());
    };

    let objects_dir = assets_path.join("objects");
    tokio::task::spawn_blocking(move || {
        place_missing(&index.objects, &objects_dir, &target, place)?;
        Ok(target)
    })
    .await
    .map_err(|e| AppError::Other(format!("Placing named assets failed: {e}")))?
}

fn place_missing(
    objects: &HashMap<String, AssetObject>,
    objects_dir: &Path,
    target: &Path,
    place: PlaceFile,
) -> Result<()> {
    for (name, asset) in objects {
        let file = target.join(safe_relative_path(name)?);
        if file.exists() {
            continue;
        }
        let dir = file.parent().unwrap_or(target);
        fs::create_dir_all(dir)?;

        let object = objects_dir.join(&asset.hash[..2]).join(&asset.hash);
        tempfile::Builder::new()
            .make_in(dir, |unfinished| place(&object, unfinished))?
            .persist(&file)
            .map_err(|e| AppError::Io(e.error))?;
    }
    Ok(())
}

fn copy(object: &Path, file: &Path) -> io::Result<()> {
    fs::copy(object, file).map(|_| ())
}

fn link_or_copy(object: &Path, file: &Path) -> io::Result<()> {
    fs::hard_link(object, file).or_else(|_| copy(object, file))
}
