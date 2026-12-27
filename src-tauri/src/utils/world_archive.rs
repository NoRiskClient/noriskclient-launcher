use crate::error::{AppError, Result};
use crate::utils::export_utils::relative_zip_path;
use crate::utils::import_safety::safe_relative_path;
use std::fs::{self, File};
use std::io::{BufWriter, ErrorKind};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

pub const LEVEL_FILE: &str = "level.dat";
const LOCK_FILE: &str = "session.lock";

pub fn export_world(world: &Path, name: &str, folder: &Path) -> Result<PathBuf> {
    let mut packed = write_archive(world, folder)?;
    let mut copy = 1;
    loop {
        let archive = folder.join(match copy {
            1 => format!("{name}.zip"),
            _ => format!("{name} ({copy}).zip"),
        });
        match packed.persist_noclobber(&archive) {
            Ok(_) => return Ok(archive),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                packed = e.file;
                copy += 1;
            }
            Err(e) => return Err(AppError::Io(e.error)),
        }
    }
}

fn write_archive(world: &Path, folder: &Path) -> Result<NamedTempFile> {
    let base = world.parent().unwrap_or(world);
    let mut unfinished = NamedTempFile::new_in(folder)?;

    let mut writer = ZipWriter::new(BufWriter::new(unfinished.as_file_mut()));
    add_folder(&mut writer, base, world)?;
    writer.finish()?;
    Ok(unfinished)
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

pub struct UnpackedWorld {
    pub name: String,
    pub path: PathBuf,
}

pub fn unpack_world(archive: &Path, target: &Path) -> Result<()> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    let roots = world_roots(&zip)?;
    if roots.len() > 1 {
        return Err(AppError::InvalidInput("The zip file contains more than one Minecraft world.".to_string()));
    }
    unpack_folders(&mut zip, &roots, &[target.to_path_buf()])
}

pub fn unpack_worlds(archive: &Path, target: &Path) -> Result<Vec<UnpackedWorld>> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    let roots = world_roots(&zip)?;
    let targets: Vec<_> = (0..roots.len()).map(|index| target.join(index.to_string())).collect();
    unpack_folders(&mut zip, &roots, &targets)?;

    let names = roots.iter().map(|root| root.file_name().unwrap_or_default().to_string_lossy().into_owned());
    Ok(names.zip(targets).map(|(name, path)| UnpackedWorld { name, path }).collect())
}

fn unpack_folders(zip: &mut ZipArchive<File>, roots: &[PathBuf], targets: &[PathBuf]) -> Result<()> {
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let path = safe_relative_path(entry.name())?;
        let Some(destination) = roots
            .iter()
            .zip(targets)
            .find_map(|(root, target)| path.strip_prefix(root).ok().map(|relative| target.join(relative)))
        else {
            continue;
        };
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

pub fn unpacked_worlds_size(archive: &Path) -> Result<u64> {
    let mut zip = ZipArchive::new(File::open(archive)?)?;
    let roots = world_roots(&zip)?;

    let mut total = 0u64;
    for index in 0..zip.len() {
        let entry = zip.by_index_raw(index)?;
        let path = safe_relative_path(entry.name())?;
        if roots.iter().any(|root| path.starts_with(root)) {
            total = total.saturating_add(entry.size());
        }
    }
    Ok(total)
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

fn world_roots(zip: &ZipArchive<File>) -> Result<Vec<PathBuf>> {
    let mut folders = world_folders(zip);
    folders.sort();
    let mut roots: Vec<PathBuf> = Vec::new();
    for folder in folders {
        if !roots.last().is_some_and(|root| folder.starts_with(root)) {
            roots.push(folder);
        }
    }
    if roots.is_empty() {
        return Err(AppError::InvalidInput("The zip file contains no Minecraft world.".to_string()));
    }
    Ok(roots)
}
