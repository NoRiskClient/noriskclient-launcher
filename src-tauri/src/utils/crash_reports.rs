use crate::support::files::read_tail_lossy;
use std::path::{Path, PathBuf};

const LOG_TAIL_BYTES: u64 = 1024 * 1024;

pub fn report_of_game(
    newest_first: &[PathBuf],
    log: &Path,
    minecraft_version: Option<&str>,
) -> Option<PathBuf> {
    let log_end = read_tail_lossy(log, LOG_TAIL_BYTES).unwrap_or_default();
    let named_in_log = |report: &&PathBuf| {
        report
            .file_name()
            .is_some_and(|name| log_end.contains(&*name.to_string_lossy()))
    };
    newest_first
        .iter()
        .find(named_in_log)
        .or_else(|| {
            newest_first
                .iter()
                .find(|report| minecraft_version.is_none_or(|version| fits_version(report, version)))
        })
        .cloned()
}

fn fits_version(report: &Path, minecraft_version: &str) -> bool {
    let Ok(bytes) = std::fs::read(report) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut versions = text
        .lines()
        .filter_map(|line| line.trim().split_once(": "))
        .filter(|(label, _)| matches!(*label, "Minecraft Version" | "Minecraft Version ID"))
        .map(|(_, version)| version.trim())
        .peekable();
    versions.peek().is_none() || versions.any(|version| version == minecraft_version)
}
