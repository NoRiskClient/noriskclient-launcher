#![cfg(target_os = "linux")]

use std::path::Path;

use noriskclient_launcher_v3_lib::utils::capture_runtime::preloadable;

#[test]
fn a_plain_hook_path_can_be_preloaded() {
    assert!(preloadable(Path::new("/home/player/.local/share/norisk/capture/libnorisk_glhook.so")));
}

#[test]
fn a_hook_path_that_ld_preload_would_split_is_refused() {
    assert!(!preloadable(Path::new("/home/my player/norisk/libnorisk_glhook.so")));
    assert!(!preloadable(Path::new("/mnt/games:ssd/norisk/libnorisk_glhook.so")));
}
