use crate::error::{AppError, Result};
use async_zip::tokio::read::seek::ZipFileReader;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use futures::AsyncReadExt;
use log::{debug, warn};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use tokio::fs::File;

pub const ONE_DAY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

pub async fn remove_older_than(dir: &Path, max_age: std::time::Duration) -> u32 {
    remove_matching_older_than(dir, max_age, |_| true).await
}

pub async fn remove_matching_older_than(dir: &Path, max_age: std::time::Duration, matches: impl Fn(&Path) -> bool) -> u32 {
    let mut removed = 0;
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return removed;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if !matches(&entry.path()) {
            continue;
        }
        let Ok(meta) = entry.metadata().await else {
            continue;
        };
        let stale = meta
            .modified()
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age >= max_age);
        if !stale {
            continue;
        }
        let outcome = if meta.is_dir() {
            tokio::fs::remove_dir_all(entry.path()).await
        } else {
            tokio::fs::remove_file(entry.path()).await
        };
        match outcome {
            Ok(()) => removed += 1,
            Err(e) => warn!("Could not remove stale {}: {}", entry.path().display(), e),
        }
    }
    removed
}

/// Writes `contents` to `path` atomically: readers see either the previous file or the
/// complete new one, never a half-written mix.
///
/// Neither Rust nor Java has a native atomic *write* — the portable pattern is temp file
/// → fsync → rename (Java's rename equivalent is `Files.move(.., ATOMIC_MOVE)`).
/// `tempfile::persist()` only does the rename and explicitly does not sync, so the fsync
/// is on us: without it a crash can persist the rename while the data is still in the
/// page cache, leaving a truncated file.
///
/// The temp file is created in the target directory, so it shares the filesystem (rename
/// stays atomic) and concurrent writers get distinct temp names. Blocking std::fs on a
/// worker thread because the handle must be closed before the rename — Windows fails the
/// rename otherwise, and tokio's File closes on drop asynchronously.
pub async fn write_atomic<P: AsRef<Path>, C: AsRef<[u8]>>(path: P, contents: C) -> Result<()> {
    let path = path.as_ref().to_path_buf();
    let contents = contents.as_ref().to_vec();

    tokio::task::spawn_blocking(move || write_atomic_sync(&path, &contents))
        .await
        .map_err(|e| AppError::Other(format!("Atomic write task failed: {e}")))?
}

pub fn write_atomic_sync(path: &Path, contents: &[u8]) -> Result<()> {
    // A bare filename has a parent of Some("") — the temp file still belongs next to it
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => std::path::PathBuf::from("."),
    };

    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(AppError::Io)?;
    tmp.write_all(contents).map_err(AppError::Io)?;
    tmp.as_file().sync_all().map_err(AppError::Io)?;
    tmp.persist(path).map_err(|e| AppError::Io(e.error))?;
    Ok(())
}

pub async fn scan_object_store(root: &Path) -> HashMap<String, u64> {
    let root = root.to_path_buf();
    tokio::task::spawn_blocking(move || scan_object_store_sync(root))
        .await
        .unwrap_or_default()
}

fn scan_object_store_sync(root: PathBuf) -> HashMap<String, u64> {
    let mut files = HashMap::new();
    let mut pending = vec![root];
    while let Some(dir) = pending.pop() {
        let reader = match std::fs::read_dir(&dir) {
            Ok(reader) => reader,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                warn!("Could not list {}: {}", dir.display(), e);
                continue;
            }
        };
        for entry in reader.flatten() {
            let Ok(metadata) = entry.metadata() else {
                continue;
            };
            if metadata.is_dir() {
                pending.push(entry.path());
            } else {
                files.insert(entry.file_name().to_string_lossy().into_owned(), metadata.len());
            }
        }
    }
    files
}

// A few hundred KB can unpack to gigabytes, so entries of unknown archives are only read up to a limit.
const MAX_ICON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

/// Helper function to read a specific zip entry by index and encode it as Base64
async fn read_zip_entry_as_base64(
    zip: &mut ZipFileReader<tokio::io::BufReader<tokio::fs::File>>,
    entry_index: usize,
    entry_filename_for_error: &str,
) -> Result<String> {
    let entry_reader = zip.reader_with_entry(entry_index).await.map_err(|e| {
        AppError::ArchiveReadError(format!(
            "Failed to create reader for entry {}: {}",
            entry_filename_for_error, e
        ))
    })?;

    let mut buffer = Vec::new();
    entry_reader
        .take(MAX_ICON_BYTES + 1)
        .read_to_end(&mut buffer)
        .await
        .map_err(|e| {
            AppError::ArchiveReadError(format!(
                "Failed to read content of {}: {}",
                entry_filename_for_error, e
            ))
        })?;
    if buffer.len() as u64 > MAX_ICON_BYTES {
        return Err(AppError::ArchiveReadError(format!(
            "{} is too large for an icon",
            entry_filename_for_error
        )));
    }

    let base64_string = STANDARD.encode(&buffer);
    Ok(base64_string)
}

/// Finds the icon a Fabric mod declares in its `fabric.mod.json` and returns its entry index.
async fn find_fabric_icon_index(
    zip: &mut ZipFileReader<tokio::io::BufReader<tokio::fs::File>>,
) -> Option<usize> {
    let names: Vec<String> = zip
        .file()
        .entries()
        .iter()
        .map(|entry| entry.filename().as_str().unwrap_or_default().to_string())
        .collect();
    let manifest_index = names.iter().position(|name| name == "fabric.mod.json")?;

    let mut manifest = Vec::new();
    let reader = zip.reader_with_entry(manifest_index).await.ok()?;
    reader
        .take(MAX_MANIFEST_BYTES)
        .read_to_end(&mut manifest)
        .await
        .ok()?;
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).ok()?;

    let icon = match manifest.get("icon")? {
        serde_json::Value::String(path) => path.as_str(),
        // Mods can also declare several icons, keyed by their width in pixels.
        serde_json::Value::Object(icons) => icons
            .iter()
            .max_by_key(|(width, _)| width.parse::<u32>().unwrap_or(0))?
            .1
            .as_str()?,
        _ => return None,
    };
    let icon = icon.trim_start_matches("./").trim_start_matches('/');
    names.iter().position(|name| name == icon)
}

/// Finds the icon within a zip or jar archive and returns its content as a Base64 encoded string.
/// Prioritizes the icon declared in fabric.mod.json, then pack.png, then icon.png in root, then other root PNGs,
/// then any subdirectory PNG.
///
/// # Arguments
///
/// * `archive_path` - The path to the `.zip` or `.jar` file.
///
/// # Returns
///
/// A `Result` containing the Base64 encoded string of the first PNG found, or an `AppError`.
pub async fn find_first_png_in_archive_as_base64(archive_path: &Path) -> Result<String> {
    if !archive_path.exists() {
        debug!("Archive not found at path: {}", archive_path.display());
        return Err(AppError::FileNotFound(archive_path.to_path_buf()));
    }
    debug!(
        "Attempting to find PNG in archive: {}",
        archive_path.display()
    );

    let file = File::open(archive_path)
        .await
        .map_err(|e| AppError::Io(e))?;
    let reader = tokio::io::BufReader::new(file);

    let mut zip = ZipFileReader::with_tokio(reader).await.map_err(|e| {
        AppError::ArchiveReadError(format!(
            "Failed to read archive {}: {}",
            archive_path.display(),
            e
        ))
    })?;

    if let Some(index) = find_fabric_icon_index(&mut zip).await {
        debug!("Using the icon declared in fabric.mod.json (index {})", index);
        return read_zip_entry_as_base64(&mut zip, index, "fabric.mod.json icon").await;
    }

    let entries = zip.file().entries().to_vec(); // Clone to allow mutable borrow of zip later

    let mut root_pack_png_idx: Option<usize> = None;
    let mut root_icon_png_idx: Option<usize> = None;
    let mut first_other_root_png_idx: Option<usize> = None;
    let mut first_subdir_png_idx: Option<usize> = None;

    for index in 0..entries.len() {
        let entry = match entries.get(index) {
            Some(e) => e,
            None => continue, // Should not happen if iterating up to entries.len()
        };

        let filename = match entry.filename().as_str() {
            Ok(s) => s,
            Err(_) => {
                debug!("Skipping entry with non-UTF8 filename at index {}", index);
                continue; // Skip non-UTF8 filenames
            }
        };

        if !filename.to_lowercase().ends_with(".png") {
            continue; // Not a PNG file
        }

        let is_root_file = !filename.contains('/');

        if is_root_file {
            if filename.eq_ignore_ascii_case("pack.png") {
                if root_pack_png_idx.is_none() {
                    debug!("Found potential root 'pack.png': {}", filename);
                    root_pack_png_idx = Some(index);
                }
            } else if filename.eq_ignore_ascii_case("icon.png") {
                if root_icon_png_idx.is_none() {
                    debug!("Found potential root 'icon.png': {}", filename);
                    root_icon_png_idx = Some(index);
                }
            } else {
                if first_other_root_png_idx.is_none() {
                    debug!("Found potential other root PNG: {}", filename);
                    first_other_root_png_idx = Some(index);
                }
            }
        } else {
            // Is a subdirectory file
            if first_subdir_png_idx.is_none() {
                debug!("Found potential subdirectory PNG: {}", filename);
                first_subdir_png_idx = Some(index);
            }
        }
    }

    // Determine which index to use based on priority
    let final_idx_to_read: Option<usize> = root_pack_png_idx
        .or(root_icon_png_idx)
        .or(first_other_root_png_idx)
        .or(first_subdir_png_idx);

    if let Some(index_to_read) = final_idx_to_read {
        let entry_to_read = entries.get(index_to_read).unwrap(); // Safe due to previous checks
        let filename_for_error = entry_to_read
            .filename()
            .as_str()
            .unwrap_or("[unknown filename]")
            .to_string(); // Fallback for error

        debug!(
            "Selected PNG to read: {} (index {})",
            filename_for_error, index_to_read
        );
        return read_zip_entry_as_base64(&mut zip, index_to_read, &filename_for_error).await;
    }

    debug!("No PNG found in archive: {}", archive_path.display());
    Err(AppError::PngNotFoundInArchive(archive_path.to_path_buf()))
}


/// Reads the content of a file into a string, replacing invalid UTF-8 sequences.
///
/// If the file doesn't exist, returns `Ok("".to_string())`.
///
/// # Arguments
///
/// * `file_path` - The path to the file to read.
///
/// # Returns
///
/// A `Result` containing the file content as a `String`, or an `AppError` if reading fails.
pub async fn read_file_content_lossy(file_path: &Path) -> Result<String> {
    // Check if the file exists
    if !file_path.exists() {
        log::warn!(
            "File not found at {}, returning empty content.",
            file_path.display()
        );
        return Ok("".to_string()); // Return empty string if file not found
    }

    // Read file content as bytes first to handle potential invalid UTF-8
    match tokio::fs::read(file_path).await {
        Ok(bytes) => {
            // Convert bytes to string, replacing invalid sequences
            let content = String::from_utf8_lossy(&bytes).to_string();
            log::info!(
                "Successfully read {} bytes (lossy converted) from file {}",
                bytes.len(),
                file_path.display()
            );
            Ok(content)
        }
        Err(e) => {
            log::error!("Failed to read file content {}: {}", file_path.display(), e);
            Err(AppError::Io(e))
        }
    }
}

/// Reads the content of a log file (`.log` or `.log.gz`) into a string.
/// Supports plain text and gzip compressed files.
///
/// If the file doesn't exist, returns `Ok("".to_string())`.
/// Invalid UTF-8 sequences are replaced lossily.
///
/// # Arguments
///
/// * `log_path` - The path to the log file.
///
/// # Returns
///
/// A `Result` containing the log content as a `String`, or an `AppError` if reading or decompression fails.
pub async fn read_log_file_content(log_path: &Path) -> Result<String> {
    // Check if the file exists
    if !log_path.exists() {
        log::warn!(
            "Log file not found at {}, returning empty content.",
            log_path.display()
        );
        return Ok("".to_string()); // Return empty string if file not found
    }

    let filename = log_path.file_name().and_then(|n| n.to_str()).unwrap_or("");

    if filename.ends_with(".log.gz") {
        // Handle gzipped file
        log::debug!("Reading gzipped log file: {}", log_path.display());
        match tokio::fs::File::open(log_path).await {
            Ok(file) => {
                let buf_reader = tokio::io::BufReader::new(file);
                let mut decoder = async_compression::tokio::bufread::GzipDecoder::new(buf_reader);
                let mut decompressed_bytes = Vec::new();
                match tokio::io::copy(&mut decoder, &mut decompressed_bytes).await {
                    Ok(bytes_copied) => {
                        let raw_content = String::from_utf8_lossy(&decompressed_bytes).to_string();
                        // Mask sensitive information before returning
                        let safe_content = crate::utils::security_utils::mask_sensitive_data(&raw_content);
                        log::info!(
                            "Successfully read and decompressed {} bytes from gzipped log file {}",
                            bytes_copied,
                            log_path.display()
                        );
                        Ok(safe_content)
                    }
                    Err(e) => {
                        log::error!(
                            "Failed to decompress gzipped log file {}: {}",
                            log_path.display(),
                            e
                        );
                        Err(AppError::Io(e))
                    }
                }
            }
            Err(e) => {
                log::error!(
                    "Failed to open gzipped log file {}: {}",
                    log_path.display(),
                    e
                );
                Err(AppError::Io(e))
            }
        }
    } else if filename.ends_with(".log") || filename.ends_with(".txt") {
        // Handle plain text file (.log or .txt for crash reports) using existing function, then mask sensitive data
        log::debug!("Reading plain text log/crash file: {}", log_path.display());
        match read_file_content_lossy(log_path).await {
            Ok(raw_content) => {
                // Mask sensitive information before returning
                let safe_content = crate::utils::security_utils::mask_sensitive_data(&raw_content);
                Ok(safe_content)
            }
            Err(e) => Err(e),
        }
    } else {
        // Handle unsupported file type
        log::warn!(
            "Unsupported log file type at {}, returning empty content.",
            log_path.display()
        );
        Ok("".to_string()) // Or return an error if preferred
    }
}
