use crate::config::{ProjectDirsExt, HTTP_CLIENT, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::downloads::mod_resolver::TargetMod;
use crate::minecraft::dto::forge_install_profile::ForgeInstallProfile;
use crate::minecraft::dto::forge_meta::ForgeVersion;
use crate::minecraft::launch::version::compare_versions;
use crate::utils::download_utils::{DownloadConfig, DownloadUtils};
use futures::stream::{iter, StreamExt};
use log::{info, trace};
use reqwest::StatusCode;
use serde::Deserialize;
use std::cmp::Ordering;
use std::path::PathBuf;
use tokio::fs;

const DEFAULT_CONCURRENT_DOWNLOADS: usize = 10;
const JAVA_FIXER_PATH: &str = "net/minecraftforge/lex/legacyjavafixer/1.0/legacyjavafixer-1.0.jar";
const JAVA_FIXER_SHA1: &str = "a11b502bef19f49bfc199722b94da5f3d7b470a8";
const OLDEST_FORGELOADER_VERSION: &str = "1.7.10";
const FORGELOADER_1_17_JAVA: u32 = 17;
const FORGELOADER_URL: &str = "https://assets.norisk.gg/api/v1/assets/forgeloader";

pub fn has_forgeloader(minecraft_version: &str) -> bool {
    compare_versions(minecraft_version, OLDEST_FORGELOADER_VERSION) != Ordering::Less
}

pub fn forgeloader_minecraft_version<'a>(loader: &str, minecraft_version: &'a str) -> &'a str {
    match (loader, minecraft_version) {
        ("forge", "1.18" | "1.18.1") => "1.17.1",
        _ => minecraft_version,
    }
}

pub fn required_java(loader: &str, minecraft_version: &str, minecraft_java: u32) -> u32 {
    match (loader, minecraft_version) {
        ("forge", "1.17.1") => minecraft_java.max(FORGELOADER_1_17_JAVA),
        _ => minecraft_java,
    }
}

fn is_bundled_forge(library_name: &str) -> bool {
    library_name.starts_with("net.minecraftforge:minecraftforge:")
}

pub fn legacy_library_path(library_name: &str, installer_version: &str) -> Option<String> {
    if is_bundled_forge(library_name) {
        return Some(format!(
            "net/minecraftforge/forge/{installer_version}/minecraftforge-universal-{installer_version}.jar"
        ));
    }

    let mut parts = library_name.split(':');
    let (group, artifact, version) = (parts.next()?, parts.next()?, parts.next()?);
    let suffix = if group == "net.minecraftforge" && artifact == "forge" { "-universal" } else { "" };
    Some(format!(
        "{}/{artifact}/{version}/{artifact}-{version}{suffix}.jar",
        group.replace('.', "/")
    ))
}

#[derive(Debug, Deserialize)]
pub struct ForgeloaderResolveResponse {
    pub artifact_version: String,
    pub download_url: String,
}

pub async fn fetch_forgeloader_resolution(
    base_url: &str,
    loader: &str,
    mc_version: &str,
) -> Result<Option<ForgeloaderResolveResponse>> {
    let url = format!("{}?loader={}&mc={}", base_url, loader, mc_version);
    let response = HTTP_CLIENT
        .get(&url)
        .send()
        .await
        .map_err(|e| AppError::RequestError(format!("forgeloader resolve request failed: {}", e)))?;
    let status = response.status();
    if status == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(AppError::Other(format!(
            "forgeloader resolver returned {} for {} {}",
            status, loader, mc_version
        )));
    }
    response
        .json::<ForgeloaderResolveResponse>()
        .await
        .map(Some)
        .map_err(|e| AppError::Other(format!("forgeloader resolver response parse failed: {}", e)))
}

pub struct ForgeLibrariesDownload {
    base_path: PathBuf,
    concurrent_downloads: usize,
}

impl ForgeLibrariesDownload {
    pub fn new() -> Self {
        let base_path = LAUNCHER_DIRECTORY.libraries_dir();
        Self {
            base_path,
            concurrent_downloads: DEFAULT_CONCURRENT_DOWNLOADS,
        }
    }

    pub fn set_concurrent_downloads(&mut self, count: usize) {
        self.concurrent_downloads = count;
    }

    pub async fn download_libraries(&self, forge_version: &ForgeVersion) -> Result<()> {
        let mut downloads = Vec::new();

        for library in &forge_version.libraries {
            if let Some(downloads_info) = &library.downloads {
                if let Some(artifact) = &downloads_info.artifact {
                    downloads.push(self.download_file(artifact));
                }

                for (_, artifact) in &downloads_info.classifiers {
                    downloads.push(self.download_file(artifact));
                }
            }
        }

        info!("Found {} files to download", downloads.len());
        trace!(
            "Downloading with {} concurrent downloads",
            self.concurrent_downloads
        );

        // Execute downloads concurrently
        let results: Vec<Result<()>> = iter(downloads)
            .buffer_unordered(self.concurrent_downloads)
            .collect()
            .await;

        // Check for errors
        let errors: Vec<_> = results.into_iter().filter_map(|r| r.err()).collect();

        if !errors.is_empty() {
            info!("⚠️ Some downloads failed:");
            for error in &errors {
                info!("  - {}", error);
            }
            return Err(AppError::unreachable_or(
                errors,
                AppError::Download("Some library downloads failed".to_string()),
            ));
        }

        Ok(())
    }

    async fn download_file(
        &self,
        download_info: &crate::minecraft::dto::forge_meta::ForgeDownloadInfo,
    ) -> Result<()> {
        // Skip if URL is empty
        if download_info.url.is_empty() {
            trace!("⏩ Skipping file with empty URL: {}", download_info.path);
            return Ok(());
        }

        let target_path = self.get_library_path(download_info);
        trace!("⬇️ Downloading: {}", download_info.path);

        // Use the new centralized download utility with SHA1 verification
        let mut config = DownloadConfig::new()
            .with_streaming(false)  // Libraries are typically small-medium files
            .with_retries(3);  // Built-in retry logic

        // Add SHA1 verification if available
        if let Some(sha1) = &download_info.sha1 {
            config = config.with_sha1(sha1.clone());
        }

        DownloadUtils::download_file(&download_info.url, &target_path, config).await?;

        trace!("💾 Saved: {}", download_info.path);
        Ok(())
    }

    fn get_library_path(
        &self,
        download_info: &crate::minecraft::dto::forge_meta::ForgeDownloadInfo,
    ) -> PathBuf {
        self.base_path.join(&download_info.path)
    }

    pub async fn get_library_paths(
        &self,
        forge_version: &ForgeVersion,
        is_legacy: bool,
        installer_version: &str,
    ) -> Result<Vec<PathBuf>> {
        let mut paths = Vec::new();

        for library in &forge_version.libraries {
            if is_legacy {
                let Some(maven_path) = legacy_library_path(&library.name, installer_version) else {
                    info!("❌ Invalid legacy library format: {}", library.name);
                    continue;
                };

                let target_path = self.base_path.join(&maven_path);
                trace!("Adding Legacy Library Path: {}", target_path.display());
                paths.push(target_path);
            } else {
                // Modernes Format: Verwende downloads.artifact
                if let Some(downloads) = &library.downloads {
                    if let Some(artifact) = &downloads.artifact {
                        trace!(
                            "Adding Modern Library Path: {}",
                            self.get_library_path(artifact).display()
                        );
                        paths.push(self.get_library_path(artifact));
                    }

                    for (_, artifact) in &downloads.classifiers {
                        paths.push(self.get_library_path(artifact));
                    }
                }
            }
        }

        Ok(paths)
    }

    pub async fn download_installer_libraries(&self, profile: &ForgeInstallProfile) -> Result<()> {
        let mut downloads = Vec::new();

        for library in &profile.libraries {
            if let Some(downloads_info) = &library.downloads {
                if let Some(artifact) = &downloads_info.artifact {
                    downloads.push(self.download_file(artifact));
                }

                for (_, artifact) in &downloads_info.classifiers {
                    downloads.push(self.download_file(artifact));
                }
            }
        }

        info!("Found {} installer libraries to download", downloads.len());

        // Execute downloads concurrently
        let results: Vec<Result<()>> = iter(downloads)
            .buffer_unordered(self.concurrent_downloads)
            .collect()
            .await;

        // Check for errors
        let errors: Vec<_> = results.into_iter().filter_map(|r| r.err()).collect();

        if !errors.is_empty() {
            info!("⚠️ Some installer library downloads failed:");
            for error in &errors {
                info!("  - {}", error);
            }
            return Err(AppError::unreachable_or(
                errors,
                AppError::Download("Some installer library downloads failed".to_string()),
            ));
        }

        Ok(())
    }

    pub async fn download_legacy_libraries(&self, forge_version: &ForgeVersion) -> Result<()> {
        let mut downloads = Vec::new();
        let mut skipped = 0;
        let mut invalid = 0;

        trace!("🔍 Starting legacy library download:");
        info!(
            "📚 Total libraries to process: {}",
            forge_version.libraries.len()
        );

        for library in &forge_version.libraries {
            if is_bundled_forge(&library.name) {
                continue;
            }

            // Erstelle den Maven-Pfad aus dem Namen
            let parts: Vec<&str> = library.name.split(':').collect();
            if parts.len() < 3 {
                info!("❌ Invalid library format: {}", library.name);
                invalid += 1;
                continue;
            }

            let group = parts[0].replace('.', "/");
            let artifact = parts[1];
            let version = parts[2];

            let maven_path = format!(
                "{}/{}/{}/{}-{}.jar",
                group, artifact, version, artifact, version
            );

            // Erstelle die Download-URL
            //digga wie random ist das alles bitte einfach dann von hier anstatt maven central
            let base_url = library
                .url
                .as_deref()
                .unwrap_or("https://libraries.minecraft.net/");
            let url = format!("{}{}", base_url, maven_path);

            let target_path = self.base_path.join(&maven_path);

            // Prüfe ob die Datei bereits existiert
            if fs::try_exists(&target_path).await? {
                trace!("📦 Library already exists: {}", maven_path);
                skipped += 1;
                continue;
            }

            // Erstelle das Verzeichnis falls es nicht existiert
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent).await?;
            }

            // Füge den Download zur Liste hinzu
            downloads.push(async move {
                trace!("⬇️ Downloading: {}", maven_path);
                trace!("  📎 URL: {}", url);

                // Use the new centralized download utility for legacy libraries
                let config = DownloadConfig::new()
                    .with_streaming(false)  // Legacy libraries are typically small-medium files
                    .with_retries(2);  // Reduced retries for faster processing

                match DownloadUtils::download_file(&url, &target_path, config).await {
                    Ok(()) => {
                        trace!("✅ Successfully downloaded: {}", maven_path);
                        Ok(())
                    }
                    Err(e) => {
                        info!("❌ Failed to download library '{}': {}", library.name, e);
                        Ok(()) // Continue with other downloads even if one fails
                    }
                }
            });
        }

        info!("📊 Download Summary:");
        info!("  - Total libraries: {}", forge_version.libraries.len());
        info!("  - Already exists: {}", skipped);
        info!("  - Invalid format: {}", invalid);
        info!("  - To download: {}", downloads.len());
        info!("  - Concurrent downloads: {}", self.concurrent_downloads);

        // Führe Downloads parallel aus
        let results: Vec<Result<()>> = iter(downloads)
            .buffer_unordered(self.concurrent_downloads)
            .collect()
            .await;

        // Prüfe auf Fehler
        let errors: Vec<_> = results.into_iter().filter_map(|r| r.err()).collect();

        if !errors.is_empty() {
            info!("⚠️ Some legacy library downloads failed:");
            for error in &errors {
                info!("  - {}", error);
            }
            return Err(AppError::unreachable_or(
                errors,
                AppError::Download("Some legacy library downloads failed".to_string()),
            ));
        }

        info!("✨ All legacy libraries processed successfully!");
        Ok(())
    }

    pub async fn download_java_fixer(&self) -> Result<TargetMod> {
        let cache_path = self.base_path.join(JAVA_FIXER_PATH);
        DownloadUtils::download_file(
            &format!("https://maven.minecraftforge.net/{JAVA_FIXER_PATH}"),
            &cache_path,
            DownloadConfig::new().with_retries(3).with_sha1(JAVA_FIXER_SHA1.to_string()),
        )
        .await?;
        Ok(TargetMod {
            filename: "legacyjavafixer-1.0.jar".to_string(),
            cache_path,
            sha1: Some(JAVA_FIXER_SHA1.to_string()),
        })
    }

    pub async fn resolve_forgeloader(
        &self,
        minecraft_version: &str,
        loader: &str,
    ) -> Result<Option<PathBuf>> {
        if !has_forgeloader(minecraft_version) {
            return Ok(None);
        }
        let minecraft_version = forgeloader_minecraft_version(loader, minecraft_version);
        match fetch_forgeloader_resolution(FORGELOADER_URL, loader, minecraft_version).await {
            Ok(None) => {
                info!("There is no forgeloader for {} {}", loader, minecraft_version);
                Ok(None)
            }
            Ok(Some(resolved)) => {
                let jar_path = self.download_forgeloader(&resolved, false).await?;
                info!("Forgeloader {} → {:?}", resolved.artifact_version, jar_path);
                Ok(Some(jar_path))
            }
            Err(backend_err) => match self.find_local_forgeloader(loader, minecraft_version).await {
                Some(p) => {
                    info!("Forgeloader backend unreachable ({}); using cached {:?}", backend_err, p);
                    Ok(Some(p))
                }
                None => Err(backend_err),
            },
        }
    }

    pub async fn reload_forgeloader(&self, minecraft_version: &str, loader: &str) -> Result<()> {
        if !has_forgeloader(minecraft_version) {
            return Ok(());
        }
        let minecraft_version = forgeloader_minecraft_version(loader, minecraft_version);
        if let Some(resolved) = fetch_forgeloader_resolution(FORGELOADER_URL, loader, minecraft_version).await? {
            self.download_forgeloader(&resolved, true).await?;
        }
        Ok(())
    }

    async fn download_forgeloader(&self, resolved: &ForgeloaderResolveResponse, overwrite: bool) -> Result<PathBuf> {
        let jar_path = self.artifact_path(&resolved.artifact_version);
        let config = DownloadConfig::new()
            .with_streaming(true)
            .with_retries(3)
            .with_force_overwrite(overwrite);
        DownloadUtils::download_file(&resolved.download_url, &jar_path, config).await?;
        Ok(jar_path)
    }

    fn artifact_path(&self, artifact_version: &str) -> PathBuf {
        self.base_path.join(format!(
            "gg/norisk/nrc-forgeloader/{0}/nrc-forgeloader-{0}.jar",
            artifact_version
        ))
    }

    async fn find_local_forgeloader(&self, loader: &str, mc_version: &str) -> Option<PathBuf> {
        let dir = self.base_path.join("gg/norisk/nrc-forgeloader");
        let suffix = format!("+{}.{}", loader, mc_version);
        let mut entries = fs::read_dir(&dir).await.ok()?;
        let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(&suffix) {
                continue;
            }
            let jar = entry.path().join(format!("nrc-forgeloader-{}.jar", name));
            let meta = match fs::metadata(&jar).await {
                Ok(m) if m.is_file() => m,
                _ => continue,
            };
            let Ok(mtime) = meta.modified() else { continue };
            if best.as_ref().map_or(true, |(t, _)| mtime > *t) {
                best = Some((mtime, jar));
            }
        }
        best.map(|(_, p)| p)
    }
}
