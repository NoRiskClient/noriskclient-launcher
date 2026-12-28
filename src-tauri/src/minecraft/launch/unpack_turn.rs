use crate::minecraft::launch::launch_summary::format_duration;
use dashmap::DashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedMutexGuard};
use tokio::time::{sleep, timeout};

pub const MAX_UNPACK_TIME: Duration = Duration::from_secs(120);
const LOG_CHECK_INTERVAL: Duration = Duration::from_millis(250);
const UNPACK_ENDED: [&str; 3] = ["SpongePowered MIXIN Subsystem", "/ERROR]", "[ERROR]"];

pub type UnpackTurn = OwnedMutexGuard<()>;

#[derive(Default)]
pub struct UnpackTurns {
    folders: DashMap<PathBuf, Arc<Mutex<()>>>,
}

impl UnpackTurns {
    pub async fn wait(&self, game_directory: &Path, when_busy: impl Future<Output = ()>) -> UnpackTurn {
        let folder = tokio::fs::canonicalize(game_directory)
            .await
            .unwrap_or_else(|_| game_directory.to_path_buf());
        let turn = self.folders.entry(folder).or_default().clone();
        if let Ok(free) = turn.clone().try_lock_owned() {
            return free;
        }
        let start = Instant::now();
        log::info!("[Launch] Another game in this folder is still loading its mods, waiting for it");
        when_busy.await;
        let turn = turn.lock_owned().await;
        log::info!(
            "[Launch] Waited {} for the other game in this folder",
            format_duration(start.elapsed().as_millis())
        );
        turn
    }
}

pub async fn hold_until_unpacked(turn: UnpackTurn, game_log: PathBuf, limit: Duration) {
    if timeout(limit, unpacked(&game_log)).await.is_err() {
        log::warn!("The game did not report the end of unpacking, letting the next start continue");
    }
    drop(turn);
}

async fn unpacked(game_log: &Path) {
    while !reports_end(&tokio::fs::read(game_log).await.unwrap_or_default()) {
        sleep(LOG_CHECK_INTERVAL).await;
    }
}

fn reports_end(output: &[u8]) -> bool {
    let output = String::from_utf8_lossy(output);
    UNPACK_ENDED.iter().any(|marker| output.contains(marker))
}
