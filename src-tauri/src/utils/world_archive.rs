use crate::error::{AppError, Result};
use crate::utils::export_utils::relative_zip_path;
use crate::utils::import_safety::safe_relative_path;
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

pub const LEVEL_FILE: &str = "level.dat";
const LOCK_FILE: &str = "session.lock";

pub fn pack_world(world: &Path, archive: &Path) -> Result<()> {
    let base = world.parent().unwrap_or(world);
    let folder = archive.parent().unwrap_or(Path::new("."));
    let mut unfinished = tempfile::NamedTempFile::new_in(folder)?;

    let mut writer = ZipWriter::new(BufWriter::new(unfinished.as_file_mut()));
    add_folder(&mut writer, base, world)?;
    writer.finish()?;

    unfinished.persist(archive).map_err(|e| AppError::Io(e.error))?;
    Ok(())
}

fn add_folder(writer: &mut ZipWriter<BufWriter<&mut File>>, base: &Path, folder: &Path) -> Result<()> {
    let options = SimpleFileOptions::default().large_file(true);
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        let Some(name) = relative_zip_path(base, &path) else {
            continue;
        };
        if kind.is_dir() {
            writer.add_directory(name, options)?;
            add_folder(writer, base, &path)?;
        } else if kind.is_file() && entry.file_name() != LOCK_FILE {
            writer.start_file(name, options)?;
            std::io::copy(&mut File::open(&path)?, writer)?;
        }
    }
    Ok(())
}

pub fn unpack_world(archive: &Path, target: &Path) -> Result<()> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    let root = world_root(&zip)?;

    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let path = safe_relative_path(entry.name())?;
        let Ok(relative) = path.strip_prefix(&root) else {
            continue;
        };
        let destination = target.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&destination)?;
        } else if entry.is_file() {
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent)?;
            }
            std::io::copy(&mut entry, &mut File::create(&destination)?)?;
        }
    }
    Ok(())
}

pub fn contains_world(archive: &Path) -> Result<bool> {
    let zip = ZipArchive::new(File::open(archive)?)?;
    Ok(!world_folders(&zip).is_empty())
}

fn world_folders(zip: &ZipArchive<File>) -> Vec<PathBuf> {
    zip.file_names()
        .filter_map(|name| safe_relative_path(name).ok())
        .filter(|path| path.file_name().is_some_and(|name| name == LEVEL_FILE))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .collect()
}

fn world_root(zip: &ZipArchive<File>) -> Result<PathBuf> {
    let mut roots = world_folders(zip);
    match roots.len() {
        1 => Ok(roots.remove(0)),
        0 => Err(AppError::InvalidInput("The zip file contains no Minecraft world.".to_string())),
        _ => Err(AppError::InvalidInput("The zip file contains more than one Minecraft world.".to_string())),
    }
}
