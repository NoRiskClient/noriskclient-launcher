use crate::error::{AppError, Result};
use crate::utils::file_utils::write_atomic_sync;
use log::warn;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const FILE_LIST_NAME: &str = ".nrc-files.json";

type FileSizes = BTreeMap<PathBuf, u64>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeFiles {
    Intact,
    Damaged,
    Unknown,
}

pub async fn check_runtime_files(runtime_dir: &Path) -> RuntimeFiles {
    let runtime_dir = runtime_dir.to_path_buf();
    tokio::task::spawn_blocking(move || check(&runtime_dir))
        .await
        .unwrap_or(RuntimeFiles::Unknown)
}

pub async fn record_runtime_files(runtime_dir: &Path) -> Result<()> {
    let runtime_dir = runtime_dir.to_path_buf();
    tokio::task::spawn_blocking(move || record(&runtime_dir))
        .await
        .map_err(|e| AppError::JavaDownload(format!("Recording Java files failed: {}", e)))?
}

fn record(runtime_dir: &Path) -> Result<()> {
    let files = list_files(runtime_dir)?;
    write_atomic_sync(
        &runtime_dir.join(FILE_LIST_NAME),
        &serde_json::to_vec(&files)?,
    )
}

fn check(runtime_dir: &Path) -> RuntimeFiles {
    let Some(files) = read_file_list(runtime_dir) else {
        return RuntimeFiles::Unknown;
    };
    for (relative, expected) in &files {
        let actual = std::fs::metadata(runtime_dir.join(relative)).map(|m| m.len()).ok();
        if actual != Some(*expected) {
            warn!(
                "Java file {} in {} is damaged: expected {} bytes, found {:?}",
                relative.display(),
                runtime_dir.display(),
                expected,
                actual
            );
            return RuntimeFiles::Damaged;
        }
    }
    RuntimeFiles::Intact
}

fn read_file_list(runtime_dir: &Path) -> Option<FileSizes> {
    let content = std::fs::read(runtime_dir.join(FILE_LIST_NAME)).ok()?;
    serde_json::from_slice(&content).ok()
}

fn list_files(root: &Path) -> Result<FileSizes> {
    let mut files = FileSizes::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let metadata = entry.metadata()?;
            let path = entry.path();
            if metadata.is_dir() {
                pending.push(path);
            } else if metadata.is_file() {
                if let Ok(relative) = path.strip_prefix(root) {
                    files.insert(relative.to_path_buf(), metadata.len());
                }
            }
        }
    }
    Ok(files)
}
