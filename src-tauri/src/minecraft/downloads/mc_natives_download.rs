use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::dto::piston_meta::{DownloadInfo, Library};
use crate::utils::file_utils::write_atomic;
use async_zip::tokio::read::seek::ZipFileReader;
use log::{debug, info, warn};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::BufReader;
use tokio::sync::{Mutex, RwLock, RwLockReadGuard};

const NATIVES_DIR: &str = "natives";
const NATIVES_HASH_FILE: &str = ".natives_hash";
const DIR_NAME_LEN: usize = 16;

static STARTING_GAMES: RwLock<()> = RwLock::const_new(());
static EXTRACTION: Mutex<()> = Mutex::const_new(());

pub type NativesInUse = RwLockReadGuard<'static, ()>;

pub struct MinecraftNativesDownloadService {
    base_path: PathBuf,
}

impl MinecraftNativesDownloadService {
    pub fn new() -> Self {
        Self::in_directory(LAUNCHER_DIRECTORY.meta_dir().join(NATIVES_DIR))
    }

    pub fn in_directory(base_path: PathBuf) -> Self {
        Self { base_path }
    }

    pub fn version_dir(&self, version_id: &str) -> PathBuf {
        self.base_path.join(version_id)
    }

    pub fn natives_dir(&self, libraries: &[Library], version_id: &str) -> PathBuf {
        let sha1s: BTreeSet<&str> = libraries
            .iter()
            .flat_map(|library| {
                let classifiers = library.downloads.classifiers.iter().flat_map(|files| files.values());
                library.downloads.artifact.iter().chain(classifiers)
            })
            .map(|file| file.sha1.as_str())
            .collect();
        let digest = format!("{:x}", Sha256::digest(sha1s.into_iter().collect::<Vec<_>>().join(",")));
        self.version_dir(version_id).join(&digest[..DIR_NAME_LEN])
    }

    pub async fn prepare_for_launch(
        &self,
        libraries: &[Library],
        version_id: &str,
        use_cache: bool,
        is_version_running: impl Future<Output = bool>,
    ) -> Result<NativesInUse> {
        let in_use = match STARTING_GAMES.try_write() {
            Ok(no_other_start) => {
                if !is_version_running.await {
                    self.remove_outdated(libraries, version_id).await;
                }
                no_other_start.downgrade()
            }
            Err(_) => STARTING_GAMES.read().await,
        };
        self.extract_natives(libraries, version_id, use_cache).await?;
        Ok(in_use)
    }

    async fn remove_outdated(&self, libraries: &[Library], version_id: &str) {
        let current = self.natives_dir(libraries, version_id);
        let Ok(mut entries) = fs::read_dir(self.version_dir(version_id)).await else {
            return;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path == current {
                continue;
            }
            let removed = match entry.file_type().await {
                Ok(kind) if kind.is_dir() => fs::remove_dir_all(&path).await,
                _ => fs::remove_file(&path).await,
            };
            if let Err(e) = removed {
                debug!("Could not remove outdated natives {:?} yet: {}", path, e);
            }
        }
    }

    fn natives_to_extract<'a>(
        libraries: &'a [Library],
        os: &'a str,
        arch: &'a str,
    ) -> impl Iterator<Item = (&'a Library, &'a DownloadInfo)> {
        libraries.iter().filter_map(move |library| {
            let classifier = library.natives.as_ref()?.get(os)?;
            let classifier = classifier.replace("${arch}", if arch == "x86" { "64" } else { arch });
            let native = library.downloads.classifiers.as_ref()?.get(&classifier)?;
            Some((library, native))
        })
    }

    /// Computes a deterministic fingerprint from all native library SHA1 hashes.
    /// If any native library changes, this fingerprint will change too.
    fn compute_natives_fingerprint(libraries: &[Library], os: &str, arch: &str) -> String {
        let sha1s: BTreeSet<&str> = Self::natives_to_extract(libraries, os, arch)
            .map(|(_, native)| native.sha1.as_str())
            .collect();

        sha1s.into_iter().collect::<Vec<_>>().join(",")
    }

    pub async fn extract_natives(&self, libraries: &[Library], version_id: &str, use_cache: bool) -> Result<()> {
        let _extraction = EXTRACTION.lock().await;
        let natives_path = self.natives_dir(libraries, version_id);
        let marker_path = natives_path.join(NATIVES_HASH_FILE);

        let os = if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "macos") {
            "osx"
        } else {
            "linux"
        };

        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x86"
        };

        // Compute fingerprint from all native library SHA1s
        let current_fingerprint = Self::compute_natives_fingerprint(libraries, os, arch);

        // Check if extraction can be skipped (natives already up to date)
        if use_cache && marker_path.exists() {
            if let Ok(marker_content) = fs::read_to_string(&marker_path).await {
                let mut lines = marker_content.lines();
                let stored_fingerprint = lines.next().unwrap_or("");

                if stored_fingerprint == current_fingerprint {
                    // Fingerprint matches — verify all files still exist with correct sizes
                    let mut all_valid = true;
                    for line in lines {
                        if let Some((name, size_str)) = line.split_once(':') {
                            let expected_size: u64 = size_str.parse().unwrap_or(0);
                            let file_path = natives_path.join(name);
                            match fs::metadata(&file_path).await {
                                Ok(meta) if meta.len() == expected_size => {}
                                _ => {
                                    info!("Native file missing or wrong size: {}, re-extracting", name);
                                    all_valid = false;
                                    break;
                                }
                            }
                        }
                    }

                    if all_valid {
                        info!("Natives already up to date for {}, skipping extraction", version_id);
                        return Ok(());
                    }
                } else {
                    info!("Natives fingerprint changed for {}, re-extracting", version_id);
                }
            }
        }

        info!("Extracting natives for {}...", version_id);

        fs::create_dir_all(&natives_path).await?;

        debug!("Looking for natives for OS: {} and arch: {}", os, arch);

        let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (library, native) in Self::natives_to_extract(libraries, os, arch) {
            debug!("Extracting native: {} ({})", library.name, native.sha1);
            self.read_native_archive(native, library, &mut files).await?;
        }

        let mut marker_content = current_fingerprint;
        let mut is_complete = true;
        for (name, content) in &files {
            if let Err(e) = Self::write_if_changed(&natives_path.join(name), content).await {
                warn!("Could not write native {} for {}, trying again on the next start: {}", name, version_id, e);
                is_complete = false;
            }
            marker_content.push_str(&format!("\n{}:{}", name, content.len()));
        }
        if !is_complete {
            return Ok(());
        }
        if let Err(e) = fs::write(&marker_path, &marker_content).await {
            debug!("Could not write natives marker file: {}", e);
        }

        info!("Native extraction completed!");
        Ok(())
    }

    async fn write_if_changed(path: &Path, content: &[u8]) -> Result<()> {
        if fs::read(path).await.is_ok_and(|existing| existing == content) {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).await?;
        }
        write_atomic(path, content).await
    }

    async fn read_native_archive(
        &self,
        native: &DownloadInfo,
        library: &Library,
        files: &mut BTreeMap<String, Vec<u8>>,
    ) -> Result<()> {
        let target_path = self.get_library_path(native);

        // Read the zip file content
        let file_content = fs::read(&target_path).await?;
        let cursor = Cursor::new(file_content);
        let mut reader = BufReader::new(cursor);

        let mut zip = ZipFileReader::with_tokio(&mut reader)
            .await
            .map_err(|e| AppError::Download(e.to_string()))?;

        // Extract exclude patterns if any
        let exclude_patterns = if let Some(extract) = &library.extract {
            extract.exclude.clone().unwrap_or_default()
        } else {
            Vec::new()
        };

        debug!("    Using exclude patterns: {:?}", exclude_patterns);

        for index in 0..zip.file().entries().len() {
            let file_name = {
                let entry = &zip.file().entries().get(index).unwrap();
                entry
                    .filename()
                    .as_str()
                    .map_err(|e| AppError::Download(e.to_string()))?
                    .to_string()
            };

            let should_exclude = !exclude_patterns.is_empty()
                && exclude_patterns
                    .iter()
                    .any(|pattern| file_name.starts_with(pattern));

            if should_exclude {
                debug!("    Skipping excluded entry: {}", file_name);
                continue;
            }

            if file_name.ends_with('/') {
                continue;
            }

            let mut entry_reader = match zip.reader_with_entry(index).await {
                Ok(reader) => reader,
                Err(e) => {
                    debug!("    Error getting reader for entry: {}. Skipping file.", e);
                    continue;
                }
            };

            let mut buffer = Vec::new();
            if let Err(e) = entry_reader.read_to_end_checked(&mut buffer).await {
                debug!("    Error reading entry content: {}. Skipping file.", e);
                continue;
            }
            files.insert(file_name, buffer);
        }

        Ok(())
    }

    fn get_library_path(&self, download_info: &DownloadInfo) -> PathBuf {
        let url = &download_info.url;
        let path = url
            .split("libraries.minecraft.net/")
            .nth(1)
            .expect("Invalid library URL");

        LAUNCHER_DIRECTORY.libraries_dir().join(path)
    }
}
