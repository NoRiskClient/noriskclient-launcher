use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::minecraft::dto::forge_install_profile::ForgeInstallProfile;
use crate::minecraft::launch::forge_patcher::unquoted;
use crate::utils::download_utils::DownloadUtils;
use crate::utils::hash_utils::calculate_sha1_from_file;
use crate::utils::mod_cache_cleanup::is_damaged_jar;
use crate::utils::verified_files;
use log::{info, warn};
use std::path::{Path, PathBuf};

pub fn declared_patched_client_jar(declared: &str) -> Option<PathBuf> {
    let coordinate = declared.trim().strip_prefix('[')?.strip_suffix(']')?;

    let mut parts = coordinate.split(':');
    let group = parts.next()?;
    let artifact = parts.next()?;
    let version = parts.next()?;
    let file_name = match parts.next() {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.jar"),
        None => format!("{artifact}-{version}.jar"),
    };

    Some(group.split('.').chain([artifact, version, file_name.as_str()]).collect())
}

pub fn patched_client_jar(declared: Option<&str>) -> Option<PathBuf> {
    declared
        .and_then(declared_patched_client_jar)
        .map(|jar| LAUNCHER_DIRECTORY.libraries_dir().join(jar))
}

pub fn declared_patched_client_sha1(profile: &ForgeInstallProfile) -> Option<&str> {
    let declared = profile
        .processors
        .iter()
        .filter_map(|processor| processor.outputs.as_ref())
        .find_map(|outputs| outputs.get("{PATCHED}"))?;

    let sha1 = match declared.strip_prefix('{').and_then(|key| key.strip_suffix('}')) {
        Some(key) => profile.data.get(key)?.client.as_str(),
        None => declared.as_str(),
    };
    Some(unquoted(sha1))
}

pub async fn processors_needed(
    patched_client_jar: Option<&Path>,
    declared_sha1: Option<&str>,
    loader: &str,
) -> bool {
    let Some(jar) = patched_client_jar else {
        return true;
    };
    if !DownloadUtils::is_zip_file_complete(jar).await {
        info!("Patched {loader} client missing, running processors: {}", jar.display());
        return true;
    }
    if !is_intact(jar, declared_sha1).await {
        warn!("Patched {loader} client is damaged, running processors again: {}", jar.display());
        return true;
    }
    info!("Pre-patched {loader} client found: {}", jar.display());
    false
}

async fn is_intact(jar: &Path, declared_sha1: Option<&str>) -> bool {
    if verified_files::is_verified(jar, None).await {
        return true;
    }
    let intact = match declared_sha1 {
        Some(expected) => calculate_sha1_from_file(jar)
            .await
            .is_ok_and(|actual| actual.eq_ignore_ascii_case(expected)),
        None => !is_damaged_jar(jar).await,
    };
    if intact {
        verified_files::mark_verified(jar, declared_sha1).await;
    }
    intact
}

pub async fn remember_patched(patched_client_jar: Option<&Path>) {
    if let Some(jar) = patched_client_jar {
        verified_files::mark_verified(jar, None).await;
    }
}
