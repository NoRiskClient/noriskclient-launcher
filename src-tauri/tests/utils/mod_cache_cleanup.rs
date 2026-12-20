use noriskclient_launcher_v3_lib::utils::mod_cache_cleanup::{remove_broken_jars, remove_stale_parts};
use std::fs::File;
use std::io::Write;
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

#[tokio::test]
async fn only_broken_jars_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("broken.jar"), [0u8; 4096]).unwrap();
    let mut intact = zip::ZipWriter::new(File::create(dir.path().join("intact.jar")).unwrap());
    intact.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
    intact.write_all(b"{}").unwrap();
    intact.finish().unwrap();

    remove_broken_jars(dir.path()).await;

    assert!(!dir.path().join("broken.jar").exists());
    assert!(dir.path().join("intact.jar").exists());
}
