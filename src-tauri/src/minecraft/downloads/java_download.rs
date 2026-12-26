use crate::config::HTTP_CLIENT;
use crate::error::{AppError, Result};
use crate::minecraft::downloads::java_runtime_check::find_damage;
use crate::minecraft::dto::{JavaDistribution, ZuluApiResponse, ZuluPackage};
use crate::utils::download_utils::{DownloadConfig, DownloadUtils};
use crate::utils::mach_o;
use crate::utils::system_info::{Architecture, OperatingSystem, ARCHITECTURE, OS};
use flate2::read::GzDecoder;
use log::{debug, error, info, warn};
use reqwest::StatusCode;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tar::Archive;
use tokio::fs;
use tokio::sync::Mutex;
use zip::read::root_dir_common_filter;
use zip::result::ZipError;
use zip::ZipArchive;

const JAVA_DIR: &str = "java";
const CHECKSUM_TIMEOUT: Duration = Duration::from_secs(10);
const RENAME_ATTEMPTS: u32 = 10;
const RENAME_PAUSE: Duration = Duration::from_millis(300);

static INSTALL_LOCK: Mutex<()> = Mutex::const_new(());

const JAVA_BEFORE_MINECRAFT_1_19: [&str; 3] =
    ["jre-legacy", "java-runtime-alpha", "java-runtime-beta"];

pub struct JavaRuntime {
    pub dirs: [PathBuf; 2],
    pub architecture: Architecture,
}

pub fn java_architecture(
    os: OperatingSystem,
    launcher: Architecture,
    java_component: Option<&str>,
) -> Architecture {
    let has_only_x86_64_natives = os == OperatingSystem::OSX
        && launcher == Architecture::AARCH64
        && java_component.is_some_and(|component| JAVA_BEFORE_MINECRAFT_1_19.contains(&component));
    if has_only_x86_64_natives {
        Architecture::X64
    } else {
        launcher
    }
}

#[derive(Clone)]
pub struct JavaDownloadService {
    base_path: PathBuf,
}

impl JavaDownloadService {
    pub fn new() -> Self {
        Self::with_path(crate::config::standard_meta_dir().join(JAVA_DIR))
    }

    pub fn with_path(base_path: PathBuf) -> Self {
        Self { base_path }
    }

    pub fn runtime(
        &self,
        distribution: &JavaDistribution,
        version: u32,
        architecture: Architecture,
    ) -> JavaRuntime {
        let force_x86_64 = architecture != ARCHITECTURE;
        let runtime_dir = self.base_path.join(format!(
            "{}_{}{}",
            distribution.get_name(),
            version,
            if force_x86_64 { "_x86_64" } else { "" }
        ));
        let replacement_dir = with_suffix(&runtime_dir, "new");
        JavaRuntime {
            dirs: [runtime_dir, replacement_dir],
            architecture,
        }
    }

    pub async fn get_or_download_java(
        &self,
        version: u32,
        distribution: &JavaDistribution,
        java_component: Option<&str>,
    ) -> Result<PathBuf> {
        info!("Checking Java version: {}", version);

        let architecture = java_architecture(OS, ARCHITECTURE, java_component);
        info!("Java component {:?} runs on {} Java", java_component, architecture);

        let runtime = self.runtime(distribution, version, architecture);
        if let Some(java_binary) = self.find_intact_java(&runtime).await {
            return Ok(java_binary);
        }

        let service = self.clone();
        let distribution = distribution.clone();
        tokio::spawn(async move {
            service
                .install_java(version, &distribution, &runtime)
                .await
        })
        .await
        .map_err(|e| AppError::JavaDownload(format!("Java installation stopped: {}", e)))?
    }

    async fn install_java(
        &self,
        version: u32,
        distribution: &JavaDistribution,
        runtime: &JavaRuntime,
    ) -> Result<PathBuf> {
        let _guard = INSTALL_LOCK.lock().await;
        if let Some(java_binary) = self.find_intact_java(runtime).await {
            return Ok(java_binary);
        }

        info!("Downloading Java {}...", version);
        match self
            .download_java(version, distribution, runtime)
            .await
        {
            Ok(()) => self.find_intact_java(runtime).await.ok_or_else(|| {
                AppError::JavaDownload("Failed to find Java binary".to_string())
            }),
            Err(e) => self.find_unfinished_java(runtime).await.ok_or(e),
        }
    }

    async fn find_unfinished_java(&self, runtime: &JavaRuntime) -> Option<PathBuf> {
        for runtime_dir in runtime.dirs.iter().filter(|dir| dir.exists()) {
            if let Ok(java_binary) = self.find_undamaged_binary(runtime_dir, runtime.architecture).await {
                warn!("Java could not be downloaded again, using {:?}", java_binary);
                return Some(java_binary);
            }
        }
        None
    }

    pub async fn find_intact_java(&self, runtime: &JavaRuntime) -> Option<PathBuf> {
        for runtime_dir in runtime.dirs.iter().filter(|dir| dir.exists()) {
            if has_unfinished_extraction(runtime_dir) {
                warn!("The extraction of Java in {:?} never finished", runtime_dir);
                continue;
            }
            match self.find_undamaged_binary(runtime_dir, runtime.architecture).await {
                Ok(java_binary) => {
                    info!("Found existing Java installation at: {:?}", java_binary);
                    return Some(java_binary);
                }
                Err(e) => warn!("Java in {:?} cannot be used: {}", runtime_dir, e),
            }
        }
        None
    }

    async fn find_undamaged_binary(
        &self,
        runtime_dir: &Path,
        architecture: Architecture,
    ) -> Result<PathBuf> {
        let java_binary = self.find_java_binary(runtime_dir).await?;
        if !mach_o::is_built_for(&java_binary, architecture) {
            return Err(AppError::JavaDownload(format!(
                "it is not built for {architecture}"
            )));
        }
        match find_damage(&java_binary).await {
            Some(damage) => Err(AppError::JavaDownload(damage)),
            None => Ok(java_binary),
        }
    }

    pub async fn download_java(
        &self,
        version: u32,
        distribution: &JavaDistribution,
        runtime: &JavaRuntime,
    ) -> Result<()> {
        let force_x86_64 = runtime.architecture != ARCHITECTURE;
        let arch_suffix = if force_x86_64 { "_x86_64" } else { "" };
        info!(
            "Downloading Java {} for distribution: {}{}",
            version,
            distribution.get_name(),
            arch_suffix
        );

        // Get the initial URL
        let initial_url = distribution.get_url(&version, force_x86_64)?;
        info!("Java Download URL: {}", initial_url);

        // For Zulu, we need to make an extra API call to get the actual download URL
        let download_url = if distribution.requires_api_response() {
            resolve_zulu_url(&initial_url).await?
        } else {
            initial_url
        };

        let archive_path = with_suffix(&runtime.dirs[0], OS.get_archive_type()?);

        // Download Java archive using the centralized utility (fixes issue #1203)
        let mut config = DownloadConfig::new()
            .with_streaming(true)  // Java archives are large files
            .with_retries(3)  // Built-in retry logic for network issues
            .with_force_overwrite(true);  // Always download fresh Java

        if let Some(sha256) = fetch_checksum(distribution, version, force_x86_64, &download_url).await {
            config = config.with_sha256(sha256);
        }

        DownloadUtils::download_file(&download_url, &archive_path, config)
            .await
            .map_err(|e| {
                e.wrap_unless_unreachable(|e| {
                    AppError::JavaDownload(format!("Failed to download Java archive: {}", e))
                })
            })?;

        let installed = self.install_archive(&archive_path, runtime).await;
        if let Err(e) = fs::remove_file(&archive_path).await {
            warn!("Could not remove Java archive {:?}: {}", archive_path, e);
        }
        installed
    }

    pub async fn install_archive(
        &self,
        archive_path: &Path,
        runtime: &JavaRuntime,
    ) -> Result<()> {
        let staging_dir = with_suffix(&runtime.dirs[0], "partial");
        remove_dir_if_exists(&staging_dir).await?;

        let installed = self
            .extract_and_publish(archive_path, &staging_dir, runtime)
            .await;
        if installed.is_err() {
            if let Err(e) = remove_dir_if_exists(&staging_dir).await {
                warn!("Could not remove {:?}: {}", staging_dir, e);
            }
        }
        installed
    }

    async fn extract_and_publish(
        &self,
        archive_path: &Path,
        staging_dir: &Path,
        runtime: &JavaRuntime,
    ) -> Result<()> {
        info!(
            "Extracting Java archive: {:?} to {:?}",
            archive_path, staging_dir
        );
        let (archive, target) = (archive_path.to_path_buf(), staging_dir.to_path_buf());
        tokio::task::spawn_blocking(move || {
            extract_archive(&archive, &target)?;
            if let Err(e) = sync_files(&target) {
                warn!("Could not flush {:?} to disk: {}", target, e);
            }
            Ok::<(), AppError>(())
        })
        .await
        .map_err(|e| AppError::JavaDownload(format!("Java extraction stopped: {}", e)))??;

        self.find_undamaged_binary(staging_dir, runtime.architecture).await?;
        publish(staging_dir, runtime).await
    }

    async fn find_java_binary(&self, runtime_path: &Path) -> Result<PathBuf> {
        // Now that we extract directly to the target directory without the root folder,
        // we should look for the Java binary directly in standard locations
        let java_binary_paths = match OS {
            OperatingSystem::WINDOWS => vec![
                runtime_path.join("bin").join("javaw.exe"),
                runtime_path.join("jre").join("bin").join("javaw.exe"),
            ],
            OperatingSystem::OSX => vec![
                runtime_path
                    .join("Contents")
                    .join("Home")
                    .join("bin")
                    .join("java"),
                runtime_path.join("bin").join("java"),
                runtime_path.join("jre").join("bin").join("java"),
            ],
            _ => vec![
                runtime_path.join("bin").join("java"),
                runtime_path.join("jre").join("bin").join("java"),
            ],
        };

        // Try all possible paths
        for java_binary in java_binary_paths {
            debug!("Checking for Java binary at: {:?}", java_binary);
            if java_binary.exists() {
                // Check if the binary has execution permissions on linux and macOS
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;

                    let metadata = fs::metadata(&java_binary).await?;

                    if !metadata.permissions().mode() & 0o111 != 0 {
                        // try to change permissions
                        let mut permissions = metadata.permissions();
                        permissions.set_mode(0o111);
                        fs::set_permissions(&java_binary, permissions).await?;
                    }
                }

                debug!("Found Java binary at: {:?}", java_binary);
                return Ok(java_binary);
            }
        }

        debug!(
            "Java binary not found in standard locations in {:?}. Attempting recursive search.",
            runtime_path
        );
        // If we couldn't find a binary in the expected locations, let's scan the directory recursively
        self.find_java_binary_recursive(runtime_path).await
    }

    // Helper method to recursively find Java binary
    async fn find_java_binary_recursive(&self, dir: &Path) -> Result<PathBuf> {
        let binary_name = match OS {
            OperatingSystem::WINDOWS => "javaw.exe",
            _ => "java",
        };
        debug!(
            "Starting recursive search for '{}' in directory: {:?}",
            binary_name, dir
        );

        let mut dirs_to_search = vec![dir.to_path_buf()];

        while let Some(current_dir) = dirs_to_search.pop() {
            debug!("Recursively searching in: {:?}", current_dir);
            if let Ok(mut entries) = fs::read_dir(&current_dir).await {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_dir() {
                        dirs_to_search.push(path);
                    } else if path.file_name().and_then(|n| n.to_str()) == Some(binary_name) {
                        debug!("Found Java binary recursively at: {:?}", path);
                        // Found the Java binary
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::PermissionsExt;
                            let metadata = fs::metadata(&path).await?;
                            if metadata.permissions().mode() & 0o111 == 0 {
                                let mut permissions = metadata.permissions();
                                permissions.set_mode(metadata.permissions().mode() | 0o111);
                                fs::set_permissions(&path, permissions).await?;
                            }
                        }
                        return Ok(path);
                    }
                }
            }
        }

        error!(
            "Failed to find Java binary ('{}') recursively in directory: {:?}",
            binary_name, dir
        );
        Err(AppError::JavaDownload(
            "Failed to find Java binary".to_string(),
        ))
    }
}

pub async fn resolve_zulu_url(api_url: &str) -> Result<String> {
    info!("Fetching actual download URL from Zulu API...");
    let with_javafx = format!("{api_url}&javafx=true");
    let url = match fetch_zulu_url(&with_javafx).await? {
        Some(url) => url,
        None => {
            info!("Zulu has no Java with JavaFX for this system, using one without it");
            fetch_zulu_url(api_url).await?.ok_or_else(|| {
                AppError::JavaDownload("Zulu has no Java for this system".to_string())
            })?
        }
    };
    info!("Actual download URL: {}", url);
    Ok(url)
}

async fn fetch_zulu_url(api_url: &str) -> Result<Option<String>> {
    let response = HTTP_CLIENT
        .get(api_url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| AppError::JavaDownload(format!("Failed to fetch Zulu API: {}", e)))?;

    if response.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !response.status().is_success() {
        return Err(AppError::JavaDownload(format!(
            "Zulu API returned error status: {}",
            response.status()
        )));
    }

    let zulu_response: ZuluApiResponse = response.json().await.map_err(|e| {
        AppError::JavaDownload(format!("Failed to parse Zulu API response: {}", e))
    })?;
    Ok(Some(zulu_response.url))
}

async fn fetch_checksum(
    distribution: &JavaDistribution,
    version: u32,
    force_x86_64: bool,
    download_url: &str,
) -> Option<String> {
    let checksum_url = distribution.get_checksum_url(version, force_x86_64)?;
    let request = HTTP_CLIENT.get(checksum_url).timeout(CHECKSUM_TIMEOUT).send();
    let packages = match request.await.and_then(|response| response.error_for_status()) {
        Ok(response) => response.json::<Vec<ZuluPackage>>().await,
        Err(e) => Err(e),
    };
    let checksum = packages
        .inspect_err(|e| warn!("Failed to fetch the Java checksum: {}", e))
        .ok()?
        .into_iter()
        .find(|package| file_name(&package.download_url) == file_name(download_url))
        .and_then(|package| package.sha256_hash);
    if checksum.is_none() {
        warn!("No checksum known for {}", download_url);
    }
    checksum
}

fn file_name(url: &str) -> Option<&str> {
    url.rsplit('/').next()
}

fn extract_archive(archive_path: &Path, target_dir: &Path) -> Result<()> {
    if archive_path.extension().is_some_and(|extension| extension == "zip") {
        extract_zip(archive_path, target_dir)
    } else {
        extract_tar_gz(archive_path, target_dir)
    }
}

fn extract_zip(archive_path: &Path, target_dir: &Path) -> Result<()> {
    ZipArchive::new(BufReader::new(File::open(archive_path)?))
        .and_then(|mut archive| {
            archive.extract_unwrapped_root_dir(target_dir, root_dir_common_filter)
        })
        .map_err(|e| match e {
            ZipError::Io(e) => e.into(),
            e => AppError::JavaDownload(format!("Failed to extract Java archive: {}", e)),
        })
}

fn extract_tar_gz(archive_path: &Path, target_dir: &Path) -> Result<()> {
    let root_dir = tar_root_dir(archive_path)?;
    let mut archive = open_tar_gz(archive_path)?;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let relative_path = path.strip_prefix(&root_dir).unwrap_or(&path);
        if relative_path.as_os_str().is_empty() {
            continue;
        }

        let target_path = target_dir.join(relative_path);
        if let Some(parent) = target_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        entry.unpack(&target_path)?;
    }
    std::io::copy(&mut archive.into_inner(), &mut std::io::sink())?;
    Ok(())
}

fn tar_root_dir(archive_path: &Path) -> Result<PathBuf> {
    for entry in open_tar_gz(archive_path)?.entries()? {
        let path = entry?.path()?.into_owned();
        if path.components().count() == 1 {
            return Ok(path);
        }
    }
    Ok(PathBuf::new())
}

fn open_tar_gz(archive_path: &Path) -> Result<Archive<GzDecoder<BufReader<File>>>> {
    let file = BufReader::new(File::open(archive_path)?);
    Ok(Archive::new(GzDecoder::new(file)))
}

fn sync_files(dir: &Path) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            sync_files(&entry.path())?;
        } else if file_type.is_file() {
            std::fs::OpenOptions::new()
                .read(true)
                .write(cfg!(windows))
                .open(entry.path())?
                .sync_all()?;
        }
    }
    Ok(())
}

fn has_unfinished_extraction(runtime_dir: &Path) -> bool {
    OS.get_archive_type()
        .is_ok_and(|archive_type| runtime_dir.join(format!("java.{archive_type}")).exists())
}

async fn publish(staging_dir: &Path, runtime: &JavaRuntime) -> Result<()> {
    for runtime_dir in &runtime.dirs {
        let previous_dir = with_suffix(runtime_dir, "old");
        if let Err(e) = move_aside(runtime_dir, &previous_dir).await {
            warn!("Java in {:?} cannot be replaced now: {}", runtime_dir, e);
            continue;
        }

        if let Err(e) = rename_when_free(staging_dir, runtime_dir).await {
            let _ = fs::rename(&previous_dir, runtime_dir).await;
            return Err(e.into());
        }
        if let Err(e) = remove_dir_if_exists(&previous_dir).await {
            warn!("Could not remove old Java {:?}: {}", previous_dir, e);
        }
        return Ok(());
    }
    Err(AppError::JavaDownload(
        "The damaged Java is still in use".to_string(),
    ))
}

async fn move_aside(runtime_dir: &Path, previous_dir: &Path) -> std::io::Result<()> {
    remove_dir_if_exists(previous_dir).await?;
    if runtime_dir.exists() {
        fs::rename(runtime_dir, previous_dir).await?;
    }
    Ok(())
}

async fn rename_when_free(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 1..RENAME_ATTEMPTS {
        match fs::rename(from, to).await {
            Err(_) => tokio::time::sleep(RENAME_PAUSE).await,
            renamed => return renamed,
        }
    }
    fs::rename(from, to).await
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(".");
    path.push(suffix);
    PathBuf::from(path)
}

async fn remove_dir_if_exists(dir: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(dir).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
