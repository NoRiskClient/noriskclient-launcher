use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::utils::download_utils::{DownloadConfig, DownloadUtils};
use async_zip::tokio::read::seek::ZipFileReader;
use log::{info, trace};
use serde::de::DeserializeOwned;
use std::path::{Component, Path, PathBuf};
use tokio::fs;
use tokio::io::BufReader;

#[derive(Debug, Clone, Copy)]
pub struct InstallerSource {
    name: &'static str,
    group_path: &'static str,
    artifact: &'static str,
    repository: &'static str,
}

pub const FORGE_INSTALLER: InstallerSource = InstallerSource {
    name: "Forge",
    group_path: "net/minecraftforge/forge",
    artifact: "forge",
    repository: "https://maven.minecraftforge.net",
};

pub const NEOFORGE_INSTALLER: InstallerSource = InstallerSource {
    name: "NeoForge",
    group_path: "net/neoforged/neoforge",
    artifact: "neoforge",
    repository: "https://maven.neoforged.net/releases",
};

impl InstallerSource {
    pub fn artifact_path(&self, version: &str, classifier: &str) -> String {
        format!(
            "{}/{version}/{}-{version}-{classifier}.jar",
            self.group_path, self.artifact
        )
    }
}

pub fn installer_targets(file_name: &str, installer_dir: &Path, libraries_dir: &Path) -> Vec<PathBuf> {
    if file_name.ends_with('/') || !stays_inside(file_name) {
        return Vec::new();
    }

    let mut targets = Vec::new();
    if file_name.starts_with("data/") {
        targets.push(installer_dir.join(file_name));
    }
    if let Some(relative_path) = file_name.strip_prefix("maven/") {
        targets.push(libraries_dir.join(relative_path));
    }
    if file_name.ends_with(".jar") {
        let flat = installer_dir.join(file_name.rsplit('/').next().unwrap_or(file_name));
        if !targets.contains(&flat) {
            targets.push(flat);
        }
    }
    targets
}

fn stays_inside(file_name: &str) -> bool {
    !file_name.contains('\\')
        && Path::new(file_name)
            .components()
            .all(|component| matches!(component, Component::Normal(part) if !part.to_string_lossy().contains(':')))
}

pub struct LoaderInstallerDownloadService {
    source: InstallerSource,
    libraries_dir: PathBuf,
}

impl LoaderInstallerDownloadService {
    pub fn new(source: InstallerSource) -> Self {
        Self {
            source,
            libraries_dir: LAUNCHER_DIRECTORY.libraries_dir(),
        }
    }

    pub fn installer_path(&self, version: &str) -> PathBuf {
        self.libraries_dir.join(self.source.artifact_path(version, "installer"))
    }

    pub fn client_path(&self, version: &str) -> PathBuf {
        self.libraries_dir.join(self.source.artifact_path(version, "client"))
    }

    pub async fn download_installer(&self, version: &str) -> Result<PathBuf> {
        let maven_path = self.source.artifact_path(version, "installer");
        let jar_path = self.libraries_dir.join(&maven_path);
        let url = format!("{}/{}", self.source.repository, maven_path);

        info!("Downloading {} installer {}", self.source.name, version);
        trace!("Downloading from: {}", url);

        let config = DownloadConfig::new()
            .with_streaming(true)
            .with_retries(3)
            .with_force_overwrite(false);
        DownloadUtils::download_file(&url, &jar_path, config).await?;

        Ok(jar_path)
    }

    pub async fn extract_installer<V, P>(&self, version: &str) -> Result<(V, Option<P>)>
    where
        V: DeserializeOwned,
        P: DeserializeOwned,
    {
        let jar_path = self.installer_path(version);
        let installer_dir = jar_path
            .parent()
            .ok_or_else(|| AppError::Download(format!("{} has no folder", jar_path.display())))?;

        info!("Extracting {} installer: {}", self.source.name, jar_path.display());

        let mut file = BufReader::new(fs::File::open(&jar_path).await?);
        let mut zip = ZipFileReader::with_tokio(&mut file)
            .await
            .map_err(|e| AppError::Download(format!("Failed to read JAR as ZIP: {}", e)))?;

        let mut version_json = None;
        let mut install_profile_json = None;
        let mut extracted_files = 0usize;

        for index in 0..zip.file().entries().len() {
            let entry = zip.file().entries().get(index).unwrap();
            let file_name = entry
                .filename()
                .as_str()
                .map_err(|e| AppError::Download(format!("Failed to get filename: {}", e)))?
                .to_string();
            let size = entry.uncompressed_size();

            let mut missing = Vec::new();
            for target in installer_targets(&file_name, installer_dir, &self.libraries_dir) {
                if fs::metadata(&target).await.map_or(true, |m| m.len() != size) {
                    missing.push(target);
                }
            }

            let is_json = file_name == "version.json" || file_name == "install_profile.json";
            if !is_json && missing.is_empty() {
                continue;
            }

            let mut buffer = Vec::new();
            zip.reader_with_entry(index)
                .await
                .map_err(|e| AppError::Download(format!("Failed to read entry {}: {}", file_name, e)))?
                .read_to_end_checked(&mut buffer)
                .await
                .map_err(|e| AppError::Download(format!("Failed to read {}: {}", file_name, e)))?;

            match file_name.as_str() {
                "version.json" => version_json = Some(buffer),
                "install_profile.json" => install_profile_json = Some(buffer),
                _ => {
                    for target in missing {
                        if let Some(parent) = target.parent() {
                            fs::create_dir_all(parent).await?;
                        }
                        fs::write(&target, &buffer).await?;
                        trace!("Extracted {} to {}", file_name, target.display());
                        extracted_files += 1;
                    }
                }
            }
        }

        let loader_version = parse_version_json(version_json, install_profile_json.as_deref())?;
        let install_profile = install_profile_json.and_then(|json| {
            serde_json::from_slice(&json)
                .map_err(|e| info!("Failed to parse install_profile.json: {}", e))
                .ok()
        });

        info!("{} installer extracted ({} files written)", self.source.name, extracted_files);
        Ok((loader_version, install_profile))
    }
}

fn parse_version_json<V: DeserializeOwned>(version_json: Option<Vec<u8>>, install_profile_json: Option<&[u8]>) -> Result<V> {
    if let Some(json) = version_json {
        return serde_json::from_slice(&json)
            .map_err(|e| AppError::Download(format!("Failed to parse version.json: {}", e)));
    }
    let json = install_profile_json.ok_or_else(|| {
        AppError::Download("Neither version.json nor install_profile.json found in JAR".to_string())
    })?;
    let mut profile: serde_json::Value = serde_json::from_slice(json)
        .map_err(|e| AppError::Download(format!("Failed to parse install_profile.json: {}", e)))?;
    let version_info = profile
        .get_mut("versionInfo")
        .map(serde_json::Value::take)
        .ok_or_else(|| AppError::Download("versionInfo not found in install_profile.json".to_string()))?;
    serde_json::from_value(version_info)
        .map_err(|e| AppError::Download(format!("Failed to parse legacy versionInfo: {}", e)))
}
