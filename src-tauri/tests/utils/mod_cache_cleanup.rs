use noriskclient_launcher_v3_lib::utils::mod_cache_cleanup::{
    check_unpacked_mods_again, clear_fabric_cache, remove_broken_jars, remove_damaged_game_copies, remove_stale_parts,
};
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn file_aged(dir: &Path, name: &str, hours: u64) {
    let file = File::create(dir.join(name)).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600)).unwrap();
}

const CLASS_CONTENT: &[u8] = b"class bytes";

fn write_jar(path: &Path) {
    let mut jar = zip::ZipWriter::new(File::create(path).unwrap());
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    jar.start_file("net/minecraft/class_8170.class", stored).unwrap();
    jar.write_all(CLASS_CONTENT).unwrap();
    jar.finish().unwrap();
}

fn game_copy(game_directory: &Path, folder: &str) -> PathBuf {
    let dir = game_directory.join(".fabric/remappedJars").join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    let jar = dir.join("client-intermediary.jar");
    write_jar(&jar);
    jar
}

fn flip_bit_in_class(jar: &Path) {
    let mut bytes = std::fs::read(jar).unwrap();
    let position = bytes.windows(CLASS_CONTENT.len()).position(|part| part == CLASS_CONTENT).unwrap();
    bytes[position] ^= 0x80;
    std::fs::write(jar, bytes).unwrap();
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
    write_jar(&dir.path().join("intact.jar"));

    remove_broken_jars(dir.path()).await;

    assert!(!dir.path().join("broken.jar").exists());
    assert!(dir.path().join("intact.jar").exists());
}

fn broken_jar_from_an_hour_ago(dir: &Path) -> PathBuf {
    file_aged(dir, "broken.jar", 1);
    dir.join("broken.jar")
}

#[tokio::test]
async fn a_checked_jar_is_not_opened_again_but_a_new_one_is() {
    let dir = tempfile::tempdir().unwrap();
    write_jar(&dir.path().join("intact.jar"));
    remove_broken_jars(dir.path()).await;
    let checked = broken_jar_from_an_hour_ago(dir.path());
    let new = dir.path().join("new.jar");
    std::fs::write(&new, [0u8; 4096]).unwrap();

    remove_broken_jars(dir.path()).await;

    assert!(checked.exists());
    assert!(!new.exists());
}

#[tokio::test]
async fn every_jar_is_checked_again_after_a_crash() {
    let game = tempfile::tempdir().unwrap();
    let dir = game.path().join(".fabric/processedMods");
    std::fs::create_dir_all(&dir).unwrap();
    write_jar(&dir.join("intact.jar"));
    remove_broken_jars(&dir).await;
    let broken = broken_jar_from_an_hour_ago(&dir);

    check_unpacked_mods_again(game.path()).await;
    remove_broken_jars(&dir).await;

    assert!(!broken.exists());
}

#[tokio::test]
async fn only_damaged_copies_of_the_started_version_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let damaged = game_copy(dir.path(), "minecraft-1.20.4-0.20.1");
    let intact = game_copy(dir.path(), "minecraft-1.20.4-0.19.0");
    let other_version = game_copy(dir.path(), "minecraft-1.20.40-0.20.1");
    flip_bit_in_class(&damaged);
    flip_bit_in_class(&other_version);

    remove_damaged_game_copies(dir.path(), "1.20.4").await;

    assert!(!damaged.exists());
    assert!(intact.exists());
    assert!(other_version.exists());
}

#[tokio::test]
async fn clearing_the_fabric_cache_keeps_everything_else() {
    let dir = tempfile::tempdir().unwrap();
    let copy = game_copy(dir.path(), "minecraft-1.20.4-0.20.1");
    std::fs::write(dir.path().join("options.txt"), "").unwrap();

    clear_fabric_cache(dir.path()).await.unwrap();
    clear_fabric_cache(dir.path()).await.unwrap();

    assert!(!copy.exists());
    assert!(dir.path().join("options.txt").exists());
}
