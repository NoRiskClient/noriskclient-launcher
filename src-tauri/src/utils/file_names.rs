use crate::error::{AppError, Result};
#[cfg(desktop)]
use crate::utils::trash_utils::first_path_in_use;
use std::path::{Path, PathBuf};

pub const MAX_NAME: usize = 80;
#[cfg(desktop)]
const MAX_ENTRY_NAME: usize = 255;

pub fn is_sources_jar(file_name: &str) -> bool {
    file_name.to_ascii_lowercase().ends_with("-sources.jar")
}

pub fn sanitise_name(name: &str) -> Result<String> {
    checked_name(name, MAX_NAME)
}

fn checked_name(name: &str, max_length: usize) -> Result<String> {
    let name = name.trim().trim_end_matches('.').trim();

    if name.is_empty() {
        return Err(AppError::Other("a name is required".into()));
    }
    if name.chars().count() > max_length {
        return Err(AppError::Other(format!(
            "that name is longer than {max_length} characters"
        )));
    }
    if let Some(bad) = name.chars().find(|c| {
        matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
    }) {
        return Err(AppError::Other(match bad.is_control() {
            true => "a name cannot contain control characters".into(),
            false => format!("a name cannot contain {bad}"),
        }));
    }

    let stem = name.split('.').next().unwrap_or(name);
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.iter().any(|r| stem.eq_ignore_ascii_case(r)) {
        return Err(AppError::Other(format!(
            "{name} is a name Windows reserves"
        )));
    }

    Ok(name.to_string())
}

#[cfg(desktop)]
pub fn rename_beside(root: &Path, path: &Path, name: &str) -> Result<PathBuf> {
    let root = root
        .canonicalize()
        .map_err(|e| AppError::Other(format!("the folder is unreadable: {e}")))?;
    let source = path
        .canonicalize()
        .map_err(|e| AppError::Other(format!("that file no longer exists: {e}")))?;
    if !source.starts_with(&root) || !source.is_file() {
        return Err(AppError::Other(
            "refusing to rename a file outside its folder".into(),
        ));
    }
    let name = sanitise_name(name)?;
    let file_name = match source.extension().and_then(|e| e.to_str()) {
        Some(extension) => format!("{name}.{extension}"),
        None => name,
    };
    Ok(plain(move_to_name(&source, &file_name)?))
}

#[cfg(desktop)]
pub fn rename_entry(entry: &Path, name: &str) -> Result<PathBuf> {
    move_to_name(entry, &checked_name(name, MAX_ENTRY_NAME)?)
}

#[cfg(desktop)]
fn move_to_name(source: &Path, file_name: &str) -> Result<PathBuf> {
    let destination = source.with_file_name(file_name);
    if destination == source {
        return Ok(destination);
    }
    let only_case_changes = source
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|current| current.eq_ignore_ascii_case(file_name))
        && matches!((destination.canonicalize(), source.canonicalize()), (Ok(a), Ok(b)) if a == b);
    if destination.exists() && !only_case_changes {
        return Err(AppError::Other(
            "a file with that name already exists".into(),
        ));
    }
    std::fs::rename(source, &destination).map_err(|e| match first_path_in_use(source) {
        Some(path) => AppError::FileInUse(plain(path)),
        None => AppError::Other(format!("could not rename {}: {e}", source.display())),
    })?;
    Ok(destination)
}

pub fn plain(path: PathBuf) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path;
    };
    match text.strip_prefix("\\\\?\\") {
        Some(rest) => match rest.strip_prefix("UNC\\") {
            Some(share) => PathBuf::from(format!("\\\\{share}")),
            None => PathBuf::from(rest),
        },
        None => path,
    }
}
