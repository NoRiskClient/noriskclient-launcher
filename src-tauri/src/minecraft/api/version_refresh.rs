use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const REFRESH_EVERY: Duration = Duration::from_secs(10 * 60);

static LAST_REFRESH: Lazy<Mutex<HashMap<PathBuf, Instant>>> = Lazy::new(Mutex::default);

pub fn claim_refresh(cache_path: &Path, now: Instant) -> bool {
    let mut last_refresh = LAST_REFRESH.lock().unwrap_or_else(PoisonError::into_inner);
    let recent = last_refresh
        .get(cache_path)
        .is_some_and(|last| now.duration_since(*last) < REFRESH_EVERY);
    if !recent {
        last_refresh.insert(cache_path.to_path_buf(), now);
    }
    !recent
}
