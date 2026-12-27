use crate::config::{DOWNLOAD_CLIENT, HTTP_CLIENT};
use crate::error::{AppError, Result};
#[cfg(desktop)]
use crate::minecraft::launch::launch_summary::DownloadStats;
#[cfg(mobile)]
#[allow(dead_code)]
#[path = "../minecraft/launch/launch_summary.rs"]
mod launch_summary;
#[cfg(mobile)]
use launch_summary::DownloadStats;
use crate::utils::api_utils::api_error_from_body;
use crate::utils::hash_utils;
use crate::utils::verified_files;
use crate::utils::disk_space_utils::DiskSpaceUtils;
use futures::stream::StreamExt;
use log::{debug, error, trace, warn};
use rand::Rng;
use reqwest::header::{HeaderMap, CONTENT_RANGE, ETAG, IF_RANGE, RANGE, RETRY_AFTER};
use reqwest::{Response, StatusCode};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempPath;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use crate::utils::string_utils::safe_truncate;
use uuid::Uuid;

const FIRST_RETRY_WAIT: Duration = Duration::from_secs(1);
const LONGEST_RETRY_AFTER: Duration = Duration::from_secs(30);
const SIDECAR_TIMEOUT: Duration = Duration::from_secs(10);

/// Configuration for file downloads
pub struct DownloadConfig {
    /// Expected SHA1 hash for verification (optional)
    pub expected_sha1: Option<String>,
    /// Expected SHA256 hash for verification (optional)
    pub expected_sha256: Option<String>,
    /// Expected file size for verification (optional)
    pub expected_size: Option<u64>,
    /// Whether to use streaming download (recommended for large files)
    pub use_streaming: bool,
    /// Whether to overwrite existing files even if they pass verification
    pub force_overwrite: bool,
    /// Maximum number of retry attempts
    pub max_retries: u32,
    /// Custom user agent to use for the request
    pub user_agent: Option<String>,
    /// Progress callback function
    pub progress_callback: Option<Box<dyn Fn(u64, Option<u64>) + Send + Sync>>,
    /// Check disk space before download (default: true)
    pub check_disk_space: bool,
    /// Buffer percentage for disk space check (default: 0.25 = 25%)
    pub disk_space_buffer: f64,
    pub hash_existing_files: bool,
    pub trust_verified_files: bool,
    pub patient_retries: bool,
    pub stats: Option<Arc<DownloadStats>>,
}

impl std::fmt::Debug for DownloadConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DownloadConfig")
            .field("expected_sha1", &self.expected_sha1)
            .field("expected_sha256", &self.expected_sha256)
            .field("expected_size", &self.expected_size)
            .field("use_streaming", &self.use_streaming)
            .field("force_overwrite", &self.force_overwrite)
            .field("max_retries", &self.max_retries)
            .field("user_agent", &self.user_agent)
            .field("progress_callback", &"<callback function>")
            .field("check_disk_space", &self.check_disk_space)
            .field("disk_space_buffer", &self.disk_space_buffer)
            .field("hash_existing_files", &self.hash_existing_files)
            .field("trust_verified_files", &self.trust_verified_files)
            .field("patient_retries", &self.patient_retries)
            .field("stats", &self.stats.is_some())
            .finish()
    }
}

impl Clone for DownloadConfig {
    fn clone(&self) -> Self {
        Self {
            expected_sha1: self.expected_sha1.clone(),
            expected_sha256: self.expected_sha256.clone(),
            expected_size: self.expected_size,
            use_streaming: self.use_streaming,
            force_overwrite: self.force_overwrite,
            max_retries: self.max_retries,
            user_agent: self.user_agent.clone(),
            // Note: progress_callback cannot be cloned, so we set it to None
            // This is acceptable since cloning is mainly used for configuration templates
            progress_callback: None,
            check_disk_space: self.check_disk_space,
            disk_space_buffer: self.disk_space_buffer,
            hash_existing_files: self.hash_existing_files,
            trust_verified_files: self.trust_verified_files,
            patient_retries: self.patient_retries,
            stats: self.stats.clone(),
        }
    }
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            expected_sha1: None,
            expected_sha256: None,
            expected_size: None,
            use_streaming: true,
            force_overwrite: false,
            max_retries: 3,
            user_agent: None,
            progress_callback: None,
            check_disk_space: true,
            disk_space_buffer: 0.25, // 25% buffer by default
            hash_existing_files: true,
            trust_verified_files: true,
            patient_retries: false,
            stats: None,
        }
    }
}

impl DownloadConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_sha1<S: Into<String>>(mut self, sha1: S) -> Self {
        self.expected_sha1 = Some(sha1.into());
        self
    }

    pub fn with_sha256<S: Into<String>>(mut self, sha256: S) -> Self {
        self.expected_sha256 = Some(sha256.into());
        self
    }

    pub fn with_size(mut self, size: u64) -> Self {
        self.expected_size = Some(size);
        self
    }

    pub fn with_streaming(mut self, use_streaming: bool) -> Self {
        self.use_streaming = use_streaming;
        self
    }

    pub fn with_force_overwrite(mut self, force: bool) -> Self {
        self.force_overwrite = force;
        self
    }

    pub fn with_retries(mut self, retries: u32) -> Self {
        self.max_retries = retries;
        self
    }

    pub fn with_progress_callback<F>(mut self, callback: F) -> Self
    where
        F: Fn(u64, Option<u64>) + Send + Sync + 'static,
    {
        self.progress_callback = Some(Box::new(callback));
        self
    }

    pub fn with_disk_space_check(mut self, check: bool) -> Self {
        self.check_disk_space = check;
        self
    }

    pub fn with_hash_existing_files(mut self, hash_existing: bool) -> Self {
        self.hash_existing_files = hash_existing;
        self
    }

    pub fn with_trust_verified_files(mut self, trust_verified: bool) -> Self {
        self.trust_verified_files = trust_verified;
        self
    }

    pub fn with_patient_retries(mut self) -> Self {
        self.patient_retries = true;
        self
    }

    pub fn with_stats(mut self, stats: Option<Arc<DownloadStats>>) -> Self {
        self.stats = stats;
        self
    }
}

struct FailedAttempt {
    error: AppError,
    retry_after: Option<Duration>,
}

impl From<AppError> for FailedAttempt {
    fn from(error: AppError) -> Self {
        Self { error, retry_after: None }
    }
}

struct PartialDownload {
    file: TempPath,
    etag: Option<String>,
}

impl PartialDownload {
    fn new(target_path: &Path) -> Result<Self> {
        let mut name = target_path.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.part", Uuid::new_v4()));
        Ok(Self {
            file: TempPath::try_from_path(target_path.with_file_name(name))?,
            etag: None,
        })
    }

    async fn resume_point(&self) -> Option<(u64, &str)> {
        let etag = self.etag.as_deref()?;
        let received = fs::metadata(&self.file).await.ok()?.len();
        (received > 0).then_some((received, etag))
    }
}

fn resumable_etag(response: &Response) -> Option<String> {
    response.content_length()?;
    let etag = response.headers().get(ETAG)?.to_str().ok()?;
    etag.starts_with('"').then(|| etag.to_string())
}

fn continues_at(response: &Response, received: u64) -> bool {
    response.status() == StatusCode::PARTIAL_CONTENT
        && response
            .headers()
            .get(CONTENT_RANGE)
            .and_then(|range| range.to_str().ok())
            .is_some_and(|range| range.starts_with(&format!("bytes {received}-")))
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let value = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    if let Ok(seconds) = value.parse() {
        return Some(Duration::from_secs(seconds));
    }
    let until = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some(until.signed_duration_since(chrono::Utc::now()).to_std().unwrap_or_default())
}

fn retry_wait(failed_attempts: u32, retry_after: Option<Duration>) -> Option<Duration> {
    let random_share = rand::thread_rng().gen_range(0.5..1.0);
    match retry_after {
        Some(asked) if asked > LONGEST_RETRY_AFTER => None,
        Some(asked) => Some(asked + FIRST_RETRY_WAIT.mul_f64(random_share)),
        None => Some((FIRST_RETRY_WAIT * 2u32.saturating_pow(failed_attempts - 1)).mul_f64(random_share)),
    }
}

/// Central download utility for robust file downloads
pub struct DownloadUtils;

impl DownloadUtils {
    /// Downloads a file from URL to target path with comprehensive verification and error handling
    pub async fn download_file<P: AsRef<Path>>(
        url: &str,
        target_path: P,
        config: DownloadConfig,
    ) -> Result<()> {
        let target_path = target_path.as_ref();
        trace!("Starting download: {} -> {:?}", url, target_path);

        // Check if file already exists and is valid
        if !config.force_overwrite && Self::verify_existing_file(target_path, &config).await? {
            trace!("File already exists and passes verification: {:?}", target_path);
            if let Some(stats) = &config.stats {
                stats.record_cached();
            }
            return Ok(());
        }

        // Check disk space before attempting download
        if config.check_disk_space {
            // Estimate download size based on expected_size or a reasonable default
            let estimated_size = config.expected_size.unwrap_or(100 * 1024 * 1024); // Default to 100MB if unknown
            
            if let Err(e) = DiskSpaceUtils::ensure_space_for_download(
                target_path,
                estimated_size,
                config.disk_space_buffer,
            ).await {
                error!("Disk space check failed for {}: {}", url, e);
                return Err(e);
            }
        }

        let mut attempt = 0;
        let mut last_error = None;
        let mut partial = PartialDownload::new(target_path)?;

        while attempt <= config.max_retries {
            if attempt > 0 {
                warn!("Retry attempt {}/{} for: {}", attempt, config.max_retries, url);
            }

            match Self::download_attempt(url, target_path, &config, &mut partial).await {
                Ok(()) => {
                    debug!("Successfully downloaded: {} -> {:?}", url, target_path);
                    if let Some(stats) = &config.stats {
                        let bytes = fs::metadata(target_path).await.map(|m| m.len()).unwrap_or(0);
                        stats.record_downloaded(bytes);
                    }
                    return Ok(());
                }
                Err(FailedAttempt { error: e, retry_after }) => {
                    error!("Download attempt {} failed for {}: {}", attempt + 1, url, e);
                    let retryable = Self::is_retryable(&e);
                    last_error = Some(e);
                    attempt += 1;
                    if !retryable {
                        break;
                    }
                    if config.patient_retries && attempt <= config.max_retries {
                        let Some(wait) = retry_wait(attempt, retry_after) else {
                            break;
                        };
                        tokio::time::sleep(wait).await;
                    }
                }
            }
        }

        let final_error = last_error.unwrap_or_else(|| {
            AppError::Download("Unknown download error".to_string())
        });
        
        error!(
            "Download failed after {} attempts for {}: {}", 
            attempt, url, final_error
        );
        if let Some(stats) = &config.stats {
            stats.record_failed();
        }

        Err(final_error)
    }

    /// Simplified download function with minimal configuration
    pub async fn download_simple<P: AsRef<Path>>(url: &str, target_path: P) -> Result<()> {
        Self::download_file(url, target_path, DownloadConfig::default()).await
    }

    /// Download with SHA1 verification
    pub async fn download_with_sha1<P: AsRef<Path>>(
        url: &str,
        target_path: P,
        expected_sha1: &str,
    ) -> Result<()> {
        let config = DownloadConfig::default().with_sha1(expected_sha1);
        Self::download_file(url, target_path, config).await
    }

    /// Best-effort Maven `.sha1` sidecar fetch; None on any failure (caller falls back to ZIP heuristic).
    pub async fn try_fetch_sha1_sidecar(file_url: &str) -> Option<String> {
        let sha1_url = format!("{}.sha1", file_url);
        let resp = HTTP_CLIENT.get(&sha1_url).timeout(SIDECAR_TIMEOUT).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let text = resp.text().await.ok()?;
        let hash = text.split_whitespace().next()?.trim().to_string();
        if hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            Some(hash)
        } else {
            None
        }
    }

    fn is_retryable(error: &AppError) -> bool {
        match error {
            AppError::ApiError { status, .. } | AppError::HttpStatus { status, .. } => {
                matches!(status, 408 | 429) || *status >= 500
            }
            _ => true,
        }
    }

    /// Single download attempt
    async fn download_attempt(
        url: &str,
        target_path: &Path,
        config: &DownloadConfig,
        partial: &mut PartialDownload,
    ) -> std::result::Result<(), FailedAttempt> {
        // Create parent directories
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).await.map_err(|e| {
                AppError::Download(format!(
                    "Failed to create parent directory for {:?}: {}",
                    target_path, e
                ))
            })?;
        }

        // Make HTTP request
        let mut request = DOWNLOAD_CLIENT.get(url);
        
        if let Some(user_agent) = &config.user_agent {
            request = request.header("User-Agent", user_agent);
        }

        let mut received = 0;
        if let Some((resume_from, etag)) = partial.resume_point().await {
            debug!("Continuing {} at {} bytes", url, resume_from);
            request = request.header(RANGE, format!("bytes={resume_from}-")).header(IF_RANGE, etag);
            received = resume_from;
        }

        let response = request.send().await.map_err(|e| {
            let request_error = AppError::from_request(url, &e);
            error!("Request for {} failed: {}", url, request_error);
            request_error
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let retry_after = retry_after(response.headers());
            let error_msg = format!(
                "Download failed: {} returned status {} ({})",
                url, status.as_u16(), status.canonical_reason().unwrap_or("Unknown")
            );
            error!("{}", error_msg);
            let body = response.text().await.unwrap_or_default();
            error!("Response body: {}", safe_truncate(&body, 200));
            if status == StatusCode::RANGE_NOT_SATISFIABLE && partial.etag.take().is_some() {
                return Err(AppError::Download(error_msg).into());
            }
            let error = if status.is_client_error() {
                match api_error_from_body(status, body) {
                    api @ AppError::ApiError { .. } => api,
                    _ => AppError::HttpStatus { status: status.as_u16(), message: error_msg },
                }
            } else {
                AppError::Download(error_msg)
            };
            return Err(FailedAttempt { error, retry_after });
        }

        if config.use_streaming {
            if !continues_at(&response, received) {
                partial.etag = None;
                if response.status() == StatusCode::PARTIAL_CONTENT {
                    return Err(AppError::Download(format!("{url} answered with the wrong part of the file")).into());
                }
                received = 0;
                partial.etag = resumable_etag(&response).filter(|_| config.patient_retries);
            }
            Self::download_streaming(response, &partial.file, config, received).await?;
            partial.etag = None;
            Self::verify_downloaded_file(&partial.file, config).await?;
        } else {
            Self::download_in_memory(response, &partial.file, config, url).await?;
        }
        if Self::is_broken_jar(&partial.file, target_path).await {
            return Err(AppError::Download(format!("Downloaded JAR is incomplete or corrupt: {:?}", target_path)).into());
        }
        Ok(Self::publish(&partial.file, target_path, config).await?)
    }

    async fn publish(staged: &Path, target_path: &Path, config: &DownloadConfig) -> Result<()> {
        if let Err(e) = fs::rename(staged, target_path).await {
            if !config.force_overwrite && Self::verify_existing_file(target_path, config).await? {
                debug!("{:?} is in use and already complete, keeping it: {}", target_path, e);
                return Ok(());
            }
            return Err(AppError::Download(format!("Failed to replace {:?}: {}", target_path, e)));
        }
        if let Some(expected_sha1) = &config.expected_sha1 {
            verified_files::mark_verified(target_path, Some(expected_sha1)).await;
        }
        Ok(())
    }

    pub async fn is_broken_jar(file: &Path, target_path: &Path) -> bool {
        target_path.extension().is_some_and(|extension| extension == "jar") && !Self::is_zip_file_complete(file).await
    }

    /// Download using streaming (recommended for large files)
    async fn download_streaming(
        response: Response,
        target_path: &Path,
        config: &DownloadConfig,
        received: u64,
    ) -> Result<()> {
        let content_length = response.content_length().map(|remaining| received + remaining);
        trace!("Creating file for streaming download: {:?}", target_path);
        let opened = if received > 0 {
            fs::OpenOptions::new().append(true).open(target_path).await
        } else {
            fs::File::create(target_path).await
        };
        let mut file = opened.map_err(|e| {
            let error_msg = format!("Failed to create file {:?}: {}", target_path, e);
            error!("{}", error_msg);
            AppError::Download(error_msg)
        })?;

        let mut stream = response.bytes_stream();
        let mut downloaded = received;
        let mut chunk_count = 0u64;

        trace!("Starting streaming download (content_length: {:?})", content_length);
        
        while let Some(chunk_result) = stream.next().await {
            let chunk = match chunk_result {
                Ok(chunk) => chunk,
                Err(e) => {
                    let error_msg = format!("Stream error during download: {}", e);
                    error!("{}", error_msg);
                    file.flush().await?;
                    return Err(AppError::Download(error_msg));
                }
            };

            file.write_all(&chunk).await.map_err(|e| {
                let error_msg = format!("Write error for {:?}: {}", target_path, e);
                error!("{}", error_msg);
                AppError::Download(error_msg)
            })?;

            downloaded += chunk.len() as u64;
            chunk_count += 1;

            // Log progress every 1000 chunks or every 10MB for large downloads
            if chunk_count % 1000 == 0 || downloaded % (10 * 1024 * 1024) == 0 {
                trace!("Downloaded {} bytes in {} chunks", downloaded, chunk_count);
            }

            // Call progress callback if provided
            if let Some(callback) = &config.progress_callback {
                callback(downloaded, content_length);
            }
        }

        trace!("Completed streaming download: {} bytes in {} chunks", downloaded, chunk_count);

        // Ensure file is fully written to disk - CRITICAL for preventing corruption
        file.sync_all().await.map_err(|e| {
            AppError::Download(format!("Failed to sync file {:?}: {}", target_path, e))
        })?;

        // Explicitly close the file handle
        drop(file);
        Ok(())
    }

    /// Download by loading entire response into memory (for small files)
    async fn download_in_memory(
        response: Response,
        target_path: &Path,
        config: &DownloadConfig,
        url: &str,
    ) -> Result<()> {
        let bytes = response.bytes().await.map_err(|e| {
            AppError::Download(format!("Failed to read response bytes: {}", e))
        })?;

        // Call progress callback if provided
        if let Some(callback) = &config.progress_callback {
            callback(bytes.len() as u64, Some(bytes.len() as u64));
        }

        // Verify hash before writing (for in-memory downloads)
        if let Some(expected_sha1) = &config.expected_sha1 {
            trace!("Verifying SHA1 hash for downloaded content ({} bytes)", bytes.len());
            let calculated_hash = hash_utils::calculate_sha1_from_bytes(&bytes);
            if !calculated_hash.eq_ignore_ascii_case(expected_sha1) {
                let error_msg = format!(
                    "SHA1 hash mismatch (pre-write) for {}: expected {}, got {}",
                    url, expected_sha1, calculated_hash
                );
                error!("{}", error_msg);
                return Err(AppError::Download(error_msg));
            }
            trace!("SHA1 hash verification passed");
        }

        if let Some(expected_sha256) = &config.expected_sha256 {
            trace!("Verifying SHA256 hash for downloaded content ({} bytes)", bytes.len());
            let calculated_hash = hash_utils::calculate_sha256_from_bytes(&bytes);
            if !calculated_hash.eq_ignore_ascii_case(expected_sha256) {
                let error_msg = format!(
                    "SHA256 hash mismatch (pre-write) for {}: expected {}, got {}",
                    url, expected_sha256, calculated_hash
                );
                error!("{}", error_msg);
                return Err(AppError::Download(error_msg));
            }
            trace!("SHA256 hash verification passed");
        }

        let mut file = fs::File::create(target_path).await.map_err(|e| {
            AppError::Download(format!("Failed to create file {:?}: {}", target_path, e))
        })?;

        file.write_all(&bytes).await.map_err(|e| {
            AppError::Download(format!("Failed to write file {:?}: {}", target_path, e))
        })?;

        // Ensure file is fully written to disk - CRITICAL for preventing corruption
        file.sync_all().await.map_err(|e| {
            AppError::Download(format!("Failed to sync file {:?}: {}", target_path, e))
        })?;

        // Explicitly close the file handle
        drop(file);

        // Verify size after writing
        if let Some(expected_size) = config.expected_size {
            let metadata = fs::metadata(target_path).await.map_err(|e| {
                AppError::Download(format!("Failed to read metadata for {:?}: {}", target_path, e))
            })?;
            
            if metadata.len() != expected_size {
                return Err(AppError::Download(format!(
                    "Size mismatch for {:?}: expected {}, got {}",
                    target_path, expected_size, metadata.len()
                )));
            }
        }

        Ok(())
    }

    /// Check if existing file passes all verifications
    async fn verify_existing_file(target_path: &Path, config: &DownloadConfig) -> Result<bool> {
        if !target_path.exists() {
            return Ok(false);
        }

        trace!("Verifying existing file: {:?}", target_path);

        if Self::is_broken_jar(target_path, target_path).await {
            debug!("Existing JAR file failed ZIP integrity check (corrupt): {:?}", target_path);
            return Ok(false);
        }

        // Check size (fast metadata check)
        if let Some(expected_size) = config.expected_size {
            let metadata = fs::metadata(target_path).await?;
            if metadata.len() != expected_size {
                debug!(
                    "Size mismatch for existing file {:?}: expected {}, got {}",
                    target_path, expected_size, metadata.len()
                );
                return Ok(false);
            }
        }

        // Check SHA1 hash (slower - reads entire file)
        if let Some(expected_sha1) = config.expected_sha1.as_ref().filter(|_| config.hash_existing_files) {
            let already_verified =
                config.trust_verified_files && verified_files::is_verified(target_path, Some(expected_sha1)).await;
            if !already_verified {
                let calculated_hash = hash_utils::calculate_sha1_from_file(target_path).await?;
                if !calculated_hash.eq_ignore_ascii_case(expected_sha1) {
                    debug!(
                        "SHA1 mismatch for existing file {:?}: expected {}, got {}",
                        target_path, expected_sha1, calculated_hash
                    );
                    return Ok(false);
                }
                verified_files::mark_verified(target_path, Some(expected_sha1)).await;
            }
        }

        // Check SHA256 hash (slowest - reads entire file)
        if let Some(expected_sha256) = config.expected_sha256.as_ref().filter(|_| config.hash_existing_files) {
            let calculated_hash = hash_utils::calculate_sha256_from_file(target_path).await?;
            if !calculated_hash.eq_ignore_ascii_case(expected_sha256) {
                debug!(
                    "SHA256 mismatch for existing file {:?}: expected {}, got {}",
                    target_path, expected_sha256, calculated_hash
                );
                return Ok(false);
            }
        }

        trace!("Existing file passed all verifications: {:?}", target_path);
        Ok(true)
    }

    /// Verify downloaded file after writing
    async fn verify_downloaded_file(target_path: &Path, config: &DownloadConfig) -> Result<()> {
        trace!("Verifying downloaded file: {:?}", target_path);

        // Check size
        if let Some(expected_size) = config.expected_size {
            let metadata = fs::metadata(target_path).await.map_err(|e| {
                AppError::Download(format!("Failed to read metadata for {:?}: {}", target_path, e))
            })?;
            
            if metadata.len() != expected_size {
                return Err(AppError::Download(format!(
                    "Size mismatch after download for {:?}: expected {}, got {}",
                    target_path, expected_size, metadata.len()
                )));
            }
        }

        // Check SHA1 hash
        if let Some(expected_sha1) = &config.expected_sha1 {
            trace!("Verifying SHA1 hash for downloaded file: {:?}", target_path);
            let calculated_hash = hash_utils::calculate_sha1_from_file(target_path).await?;
            if !calculated_hash.eq_ignore_ascii_case(expected_sha1) {
                let error_msg = format!(
                    "SHA1 mismatch after download for {:?}: expected {}, got {}",
                    target_path, expected_sha1, calculated_hash
                );
                error!("{}", error_msg);
                return Err(AppError::Download(error_msg));
            }
            trace!("SHA1 hash verification passed for downloaded file");
        }

        // Check SHA256 hash
        if let Some(expected_sha256) = &config.expected_sha256 {
            trace!("Verifying SHA256 hash for downloaded file: {:?}", target_path);
            let calculated_hash = hash_utils::calculate_sha256_from_file(target_path).await?;
            if !calculated_hash.eq_ignore_ascii_case(expected_sha256) {
                let error_msg = format!(
                    "SHA256 mismatch after download for {:?}: expected {}, got {}",
                    target_path, expected_sha256, calculated_hash
                );
                error!("{}", error_msg);
                return Err(AppError::Download(error_msg));
            }
            trace!("SHA256 hash verification passed for downloaded file");
        }

        trace!("Downloaded file passed all verifications: {:?}", target_path);
        Ok(())
    }

    /// fix for https://github.com/NoRiskClient/issues/issues/1487
    /// Comprehensive ZIP file integrity check - detects incomplete/corrupt JAR files
    /// Checks both ZIP header and End of Central Directory record
    pub async fn is_zip_file_complete(file_path: &Path) -> bool {
        let path = file_path.to_path_buf();
        let complete = tokio::task::spawn_blocking(move || has_zip_start_and_end(&path)).await;
        let complete = matches!(complete, Ok(Ok(true)));
        if !complete {
            debug!("Not a complete ZIP file: {:?}", file_path);
        }
        complete
    }
}

const ZIP_START: &[u8] = b"PK";
const ZIP_END: &[u8] = b"PK\x05\x06";
const ZIP_END_SIZE: u64 = 22;
const ZIP_END_SIZE_WITH_COMMENT: u64 = ZIP_END_SIZE + u16::MAX as u64;

fn has_zip_start_and_end(path: &Path) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut start = [0u8; ZIP_START.len()];
    file.read_exact(&mut start)?;
    if start != ZIP_START {
        return Ok(false);
    }
    Ok(has_zip_end(&mut file, ZIP_END_SIZE)? || has_zip_end(&mut file, ZIP_END_SIZE_WITH_COMMENT)?)
}

fn has_zip_end(file: &mut std::fs::File, tail_size: u64) -> std::io::Result<bool> {
    let file_size = file.metadata()?.len();
    file.seek(SeekFrom::Start(file_size.saturating_sub(tail_size)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    Ok(tail.windows(ZIP_END.len()).any(|bytes| bytes == ZIP_END))
}
