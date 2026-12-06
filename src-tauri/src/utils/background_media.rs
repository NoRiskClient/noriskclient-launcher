use crate::error::{AppError, Result};
use std::path::{Path, PathBuf};

pub fn picked_file_path(picked: &str) -> PathBuf {
    match picked.strip_prefix("file://") {
        Some(rest) => PathBuf::from(urlencoding::decode(rest).map(|path| path.into_owned()).unwrap_or_else(|_| rest.to_string())),
        None => PathBuf::from(picked),
    }
}

pub async fn import_background(picked: &str, library: &Path) -> Result<PathBuf> {
    let source = picked_file_path(picked);
    if !tokio::fs::try_exists(&source).await.unwrap_or(false) {
        return Err(AppError::Other(format!("Background file not found: {}", source.display())));
    }
    let extension = source.extension().and_then(|ext| ext.to_str()).unwrap_or("png").to_lowercase();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or_default();
    let target = library.join(format!("background-{stamp}.{extension}"));

    tokio::fs::create_dir_all(library).await?;
    tokio::fs::copy(&source, &target).await?;

    let mut entries = tokio::fs::read_dir(library).await?;
    while let Some(entry) = entries.next_entry().await? {
        if entry.path() != target {
            let _ = tokio::fs::remove_file(entry.path()).await;
        }
    }
    Ok(target)
}
