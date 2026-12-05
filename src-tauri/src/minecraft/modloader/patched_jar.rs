use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::utils::download_utils::DownloadUtils;
use log::info;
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

pub async fn processors_needed(patched_client_jar: Option<&Path>, loader: &str) -> bool {
    match patched_client_jar {
        Some(jar) if DownloadUtils::is_zip_file_complete(jar).await => {
            info!("Pre-patched {loader} client found: {}", jar.display());
            false
        }
        Some(jar) => {
            info!("Patched {loader} client missing, running processors: {}", jar.display());
            true
        }
        None => true,
    }
}
