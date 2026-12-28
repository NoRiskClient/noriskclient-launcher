use std::path::Path;

use tauri::{AppHandle, Manager};

use crate::config::{ProjectDirsExt, LAUNCHER_DIRECTORY};
use crate::error::{AppError, Result};
use crate::utils::file_utils::write_atomic_sync;

const ICON: &[u8] = include_bytes!("../../icons/128x128.png");
const SECTION: &str = "[Desktop Entry]\n";

pub fn add_icon(app: &AppHandle) -> Result<()> {
    let binary = tauri::utils::platform::current_exe()?;
    let name = binary.file_name().unwrap_or_default().to_string_lossy();
    let data_dir = app.path().data_dir().map_err(|e| AppError::Other(e.to_string()))?;
    let path = data_dir.join("applications").join(format!("{name}-handler.desktop"));

    let icon = LAUNCHER_DIRECTORY.root_dir().join("icon.png");
    let Some(entry) = with_icon(&std::fs::read_to_string(&path)?, &icon) else {
        return Ok(());
    };
    write_atomic_sync(&icon, ICON)?;
    write_atomic_sync(&path, entry.as_bytes())
}

pub fn with_icon(entry: &str, icon: &Path) -> Option<String> {
    if entry.lines().any(|line| line.starts_with("Icon=")) {
        return None;
    }
    let (before, keys) = entry.split_once(SECTION)?;
    Some(format!("{before}{SECTION}Icon={}\n{keys}", icon.display()))
}
