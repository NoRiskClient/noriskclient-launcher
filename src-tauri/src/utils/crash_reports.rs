use crate::support::files::read_tail_lossy;
use crate::utils::log_archive::GameSession;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const LOG_TAIL_BYTES: u64 = 1024 * 1024;
const LAUNCH_MARKER: &str = "-XX:HeapDumpPath=nrc-";

pub fn launch_marker(process_id: Uuid) -> String {
    format!("{LAUNCH_MARKER}{process_id}.hprof")
}

pub fn report_of_game(
    newest_first: &[PathBuf],
    process_id: Uuid,
    session: Option<&GameSession>,
) -> Option<PathBuf> {
    let marker = launch_marker(process_id);
    let mut unmarked = Vec::new();
    for path in newest_first {
        let text = std::fs::read(path)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default();
        if text.contains(&marker) {
            return Some(path.clone());
        }
        if !text.contains(LAUNCH_MARKER) {
            unmarked.push((path, text));
        }
    }

    let log_end = session
        .and_then(|session| read_tail_lossy(&session.log, LOG_TAIL_BYTES))
        .unwrap_or_default();
    let minecraft_version = session.and_then(|session| session.minecraft_version.as_deref());
    unmarked
        .iter()
        .find(|(path, _)| named_in(&log_end, path))
        .or_else(|| {
            unmarked
                .iter()
                .find(|(_, text)| minecraft_version.is_none_or(|version| fits_version(text, version)))
        })
        .map(|(path, _)| path.to_path_buf())
}

fn named_in(log: &str, report: &Path) -> bool {
    report
        .file_name()
        .is_some_and(|name| log.contains(&*name.to_string_lossy()))
}

fn fits_version(report: &str, minecraft_version: &str) -> bool {
    let mut versions = report
        .lines()
        .filter_map(|line| line.trim().split_once(": "))
        .filter(|(label, _)| matches!(*label, "Minecraft Version" | "Minecraft Version ID"))
        .map(|(_, version)| version.trim())
        .peekable();
    versions.peek().is_none() || versions.any(|version| version == minecraft_version)
}
