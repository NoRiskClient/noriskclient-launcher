use noriskclient_launcher_v3_lib::minecraft::downloads::mc_assets_download::damaged_objects;
use noriskclient_launcher_v3_lib::utils::hash_utils::calculate_sha1_from_bytes;
use noriskclient_launcher_v3_lib::utils::repair_utils::broken_jars;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

fn write_object(objects: &Path, original: &[u8], on_disk: &[u8]) -> PathBuf {
    let hash = calculate_sha1_from_bytes(original);
    let folder = objects.join(&hash[..2]);
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join(hash);
    fs::write(&path, on_disk).unwrap();
    path
}

#[tokio::test]
async fn an_asset_with_changed_content_of_the_same_size_is_damaged() {
    let objects = tempfile::tempdir().unwrap();
    write_object(objects.path(), b"intact sound", b"intact sound");
    let damaged = write_object(objects.path(), b"other sound", b"0ther sound");

    assert_eq!(damaged_objects(objects.path()).await, [damaged]);
}

#[tokio::test]
async fn missing_and_unfinished_assets_are_no_damage() {
    let dir = tempfile::tempdir().unwrap();
    let downloading = dir.path().join("ab");
    fs::create_dir_all(&downloading).unwrap();
    fs::write(downloading.join("abcd.1.part"), "half").unwrap();

    assert!(damaged_objects(dir.path()).await.is_empty());
    assert!(damaged_objects(&dir.path().join("objects")).await.is_empty());
}

#[tokio::test]
async fn only_cut_off_mods_of_the_player_are_broken() {
    let mods = tempfile::tempdir().unwrap();
    let intact = mods.path().join("intact.jar");
    let mut jar = zip::ZipWriter::new(File::create(&intact).unwrap());
    jar.start_file("mod.txt", zip::write::SimpleFileOptions::default()).unwrap();
    jar.write_all(&[7; 2000]).unwrap();
    jar.finish().unwrap();
    let content = fs::read(&intact).unwrap();
    let cut_off = mods.path().join("cut-off.jar");
    fs::write(&cut_off, &content[..content.len() / 2]).unwrap();
    fs::write(mods.path().join("notes.txt"), "text").unwrap();
    fs::create_dir(mods.path().join("folder.jar")).unwrap();

    assert_eq!(broken_jars(mods.path()).await, [cut_off]);
    assert!(broken_jars(&mods.path().join("missing")).await.is_empty());
}
