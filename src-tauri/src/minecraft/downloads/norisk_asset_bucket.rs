use crate::config::{ProjectDirsExt, HTTP_CLIENT, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::minecraft::api::NoRiskApi;
use crate::minecraft::auth::minecraft_auth::Credentials;
use crate::minecraft::dto::norisk_meta::NoriskAssets;
use crate::minecraft::launch::launch_summary::DownloadStats;
use crate::utils::file_utils::{scan_object_store, write_atomic};
use crate::utils::hash_utils::calculate_md5_from_bytes;
use futures::stream::{self, StreamExt};
use log::{info, warn};
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::fs;

const CDN_URL: &str = "https://cdn.norisk.gg/assets";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const MANIFEST_MAX_AGE: Duration = Duration::from_secs(60 * 60);
const MAX_FAILURES: usize = 20;
const OBJECTS_DIR: &str = "objects";
const MD5_HEX_LENGTH: usize = 32;

pub struct ManifestRequest {
    norisk_token: String,
    request_uuid: String,
    is_experimental: bool,
}

impl ManifestRequest {
    pub fn for_account(account: &Credentials, is_experimental: bool) -> Result<Self> {
        Ok(Self {
            norisk_token: account.norisk_credentials.get_token_for_mode(is_experimental)?,
            request_uuid: account.id.to_string(),
            is_experimental,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingAsset {
    pub name: String,
    pub hash: String,
    pub size: u64,
}

impl MissingAsset {
    fn matches(&self, bytes: &[u8]) -> bool {
        bytes.len() as u64 == self.size
            && (self.hash.len() != MD5_HEX_LENGTH
                || calculate_md5_from_bytes(bytes).eq_ignore_ascii_case(&self.hash))
    }

    async fn link_from(&self, bucket_dirs: &[PathBuf], target: &Path) -> bool {
        for dir in bucket_dirs {
            let source = object_path_in(dir, &self.hash);
            let Ok(bytes) = fs::read(&source).await else {
                continue;
            };
            if !self.matches(&bytes) {
                continue;
            }
            let _ = fs::remove_file(target).await;
            if fs::hard_link(&source, target).await.is_ok() {
                return true;
            }
        }
        false
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct DownloadReport {
    pub downloaded: usize,
    pub reused: usize,
    pub failed: usize,
    pub interrupted: bool,
}

impl DownloadReport {
    pub fn is_complete(&self) -> bool {
        self.failed == 0 && !self.interrupted
    }
}

enum StoredAsset {
    Downloaded(u64),
    Reused,
}

pub struct NoriskAssetBucket {
    id: String,
    root: PathBuf,
    cdn_url: String,
}

impl NoriskAssetBucket {
    pub fn new(id: &str) -> Self {
        Self::at(id, Self::default_root(), CDN_URL)
    }

    pub fn at(id: &str, root: PathBuf, cdn_url: &str) -> Self {
        Self {
            id: id.to_string(),
            root,
            cdn_url: cdn_url.to_string(),
        }
    }

    pub fn default_root() -> PathBuf {
        LAUNCHER_DIRECTORY
            .meta_dir()
            .join("assets")
            .join("noriskclient")
    }

    pub fn object_path(&self, hash: &str) -> PathBuf {
        object_path_in(&self.root.join(&self.id), hash)
    }

    fn objects_dir(&self) -> PathBuf {
        self.root.join(&self.id).join(OBJECTS_DIR)
    }

    async fn other_bucket_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(mut entries) = fs::read_dir(&self.root).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                if entry.file_name() != self.id.as_str() {
                    dirs.push(entry.path());
                }
            }
        }
        dirs
    }

    fn manifest_path(&self, is_experimental: bool) -> PathBuf {
        let mode = if is_experimental { "exp" } else { "prod" };
        self.root
            .join(&self.id)
            .join(format!("manifest_{mode}.json"))
    }

    fn game_index_path(&self) -> PathBuf {
        self.root.join("indexes").join(format!("{}.json", self.id))
    }

    pub async fn recent_manifest(&self, request: &ManifestRequest) -> Result<NoriskAssets> {
        let path = self.manifest_path(request.is_experimental);
        if is_younger_than(&path, MANIFEST_MAX_AGE).await {
            if let Some(assets) = read_manifest(&path).await {
                return Ok(assets);
            }
        }
        self.fetch_manifest(request).await
    }

    pub async fn fetch_manifest(&self, request: &ManifestRequest) -> Result<NoriskAssets> {
        let path = self.manifest_path(request.is_experimental);
        let fetched = NoRiskApi::norisk_assets(
            &self.id,
            &request.norisk_token,
            &request.request_uuid,
            request.is_experimental,
        )
        .await;

        match fetched {
            Ok(assets) => {
                if let Err(e) = self.store_manifest(request.is_experimental, &assets).await {
                    warn!("[NRC Assets '{}'] Could not cache the manifest: {}", self.id, e);
                }
                Ok(assets)
            }
            Err(e) => {
                let cached = read_manifest(&path).await.ok_or(e)?;
                warn!("[NRC Assets '{}'] Backend unreachable, using the cached manifest", self.id);
                Ok(cached)
            }
        }
    }

    pub async fn store_manifest(&self, is_experimental: bool, assets: &NoriskAssets) -> Result<()> {
        if assets.objects.is_empty() {
            return Ok(());
        }
        fs::create_dir_all(self.root.join(&self.id)).await?;
        write_atomic(self.manifest_path(is_experimental), serde_json::to_vec(assets)?).await
    }

    pub async fn missing(&self, assets: &NoriskAssets) -> Vec<MissingAsset> {
        let on_disk = scan_object_store(&self.objects_dir()).await;
        let mut seen = HashSet::new();
        assets
            .objects
            .iter()
            .filter(|(_, asset)| is_object_hash(&asset.hash))
            .filter(|(_, asset)| on_disk.get(&asset.hash) != Some(&(asset.size as u64)))
            .filter(|(_, asset)| seen.insert(asset.hash.as_str()))
            .map(|(name, asset)| MissingAsset {
                name: name.clone(),
                hash: asset.hash.clone(),
                size: asset.size as u64,
            })
            .collect()
    }

    pub async fn download<F, Fut>(
        &self,
        missing: Vec<MissingAsset>,
        concurrent_downloads: usize,
        stats: Option<&DownloadStats>,
        should_stop: F,
    ) -> DownloadReport
    where
        F: Fn() -> Fut,
        Fut: Future<Output = bool>,
    {
        let other_buckets = self.other_bucket_dirs().await;
        let mut report = DownloadReport::default();
        let mut downloads = stream::iter(missing)
            .map(|asset| self.store_asset(asset, &other_buckets))
            .buffer_unordered(concurrent_downloads.max(1));

        while let Some(result) = downloads.next().await {
            match result {
                Ok(StoredAsset::Reused) => {
                    report.reused += 1;
                    if let Some(stats) = stats {
                        stats.record_cached();
                    }
                }
                Ok(StoredAsset::Downloaded(bytes)) => {
                    report.downloaded += 1;
                    if let Some(stats) = stats {
                        stats.record_downloaded(bytes);
                    }
                }
                Err(e) => {
                    warn!("[NRC Assets '{}'] {}", self.id, e);
                    report.failed += 1;
                    if let Some(stats) = stats {
                        stats.record_failed();
                    }
                }
            }
            if report.failed >= MAX_FAILURES || should_stop().await {
                report.interrupted = true;
                break;
            }
        }
        report
    }

    async fn store_asset(&self, asset: MissingAsset, other_buckets: &[PathBuf]) -> Result<StoredAsset> {
        let target = self.object_path(&asset.hash);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).await?;
        }
        if asset.link_from(other_buckets, &target).await {
            return Ok(StoredAsset::Reused);
        }
        let bytes = self.fetch_asset(&asset).await?;
        write_atomic(&target, &bytes).await?;
        Ok(StoredAsset::Downloaded(asset.size))
    }

    async fn fetch_asset(&self, asset: &MissingAsset) -> Result<Vec<u8>> {
        let MissingAsset { name, hash, .. } = asset;
        let uncached_url = format!("{}/{}/assets/{}", self.cdn_url, self.id, name);
        let cached_url = format!("{uncached_url}?v={hash}");

        let bytes = fetch_bytes(name, &cached_url).await?;
        if asset.matches(&bytes) {
            return Ok(bytes);
        }
        warn!("[NRC Assets '{}'] {}: outdated file in the CDN cache, loading it again without the cache", self.id, name);

        let bytes = fetch_bytes(name, &uncached_url).await?;
        if asset.matches(&bytes) {
            return Ok(bytes);
        }
        Err(AppError::Download(format!(
            "{name}: {} bytes do not match hash {hash}",
            bytes.len()
        )))
    }

    pub async fn remove_unreferenced(&self) -> Result<usize> {
        let Some(referenced) = self.referenced_hashes().await else {
            return Ok(0);
        };
        let mut removed = 0;
        for hash in scan_object_store(&self.objects_dir()).await.into_keys() {
            if !is_object_hash(&hash) || referenced.contains(&hash) {
                continue;
            }
            match fs::remove_file(self.object_path(&hash)).await {
                Ok(()) => removed += 1,
                Err(e) => warn!("[NRC Assets '{}'] Could not remove {}: {}", self.id, hash, e),
            }
        }
        if removed > 0 {
            info!("[NRC Assets '{}'] Removed {} outdated files", self.id, removed);
        }
        Ok(removed)
    }

    async fn referenced_hashes(&self) -> Option<HashSet<String>> {
        let mut hashes = HashSet::new();
        for path in [
            self.manifest_path(false),
            self.manifest_path(true),
            self.game_index_path(),
        ] {
            if !fs::try_exists(&path).await.unwrap_or(true) {
                continue;
            }
            let assets = read_manifest(&path).await?;
            hashes.extend(assets.objects.into_values().map(|asset| asset.hash));
        }
        (!hashes.is_empty()).then_some(hashes)
    }
}

async fn fetch_bytes(name: &str, url: &str) -> Result<Vec<u8>> {
    let response = async {
        HTTP_CLIENT
            .get(url)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await
    };
    let bytes = response
        .await
        .map_err(|e| AppError::Download(format!("{name}: {e}")))?;
    Ok(bytes.into())
}

fn object_path_in(bucket_dir: &Path, hash: &str) -> PathBuf {
    let shard = hash.get(..2).unwrap_or(hash);
    bucket_dir.join(OBJECTS_DIR).join(shard).join(hash)
}

async fn read_manifest(path: &Path) -> Option<NoriskAssets> {
    let bytes = fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn is_younger_than(path: &Path, max_age: Duration) -> bool {
    let modified = fs::metadata(path).await.and_then(|m| m.modified());
    modified
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age < max_age)
}

fn is_object_hash(name: &str) -> bool {
    name.len() >= MD5_HEX_LENGTH && name.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}
