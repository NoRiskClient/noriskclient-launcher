use crate::error::{AppError, Result};
use std::path::Path;
use std::process::Command;

pub fn run_pre_launch_hook(hook: &str, game_directory: &Path) -> Result<()> {
    let mut parts = hook.split(' ');
    let Some(program) = parts.next() else {
        return Ok(());
    };

    let status = Command::new(program)
        .args(parts)
        .current_dir(game_directory)
        .status()
        .map_err(|e| {
            AppError::ProcessSpawnFailed(format!(
                "Pre-launch hook \"{program}\": {e}. Change or clear it in Settings > Advanced > Game Hooks"
            ))
        })?;

    if !status.success() {
        return Err(AppError::Other(format!(
            "Pre-launch hook failed with exit code: {}",
            status.code().unwrap_or(-1)
        )));
    }
    Ok(())
}
