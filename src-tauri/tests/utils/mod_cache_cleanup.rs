use noriskclient_launcher_v3_lib::utils::mod_cache_cleanup::remove_stale_parts;
use std::fs::File;
use std::path::Path;
use std::time::{Duration, SystemTime};

fn file_aged(dir: &Path, name: &str, hours: u64) {
    let file = File::create(dir.join(name)).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
}

#[tokio::test]
async fn only_old_unfinished_downloads_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    file_aged(dir.path(), "old.jar.1.part", 25);
    file_aged(dir.path(), "running.jar.2.part", 1);
    file_aged(dir.path(), "old.jar", 25);

    assert_eq!(remove_stale_parts(dir.path()).await, 1);

    assert!(!dir.path().join("old.jar.1.part").exists());
    assert!(dir.path().join("running.jar.2.part").exists());
    assert!(dir.path().join("old.jar").exists());
}
