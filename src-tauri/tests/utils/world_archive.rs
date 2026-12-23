use noriskclient_launcher_v3_lib::utils::world_archive::{pack_world, unpack_world};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn archive_with(folder: &Path, names: &[&str]) -> PathBuf {
    let path = folder.join("world.zip");
    let mut writer = ZipWriter::new(fs::File::create(&path).unwrap());
    for name in names {
        writer.start_file(*name, SimpleFileOptions::default()).unwrap();
        writer.write_all(name.as_bytes()).unwrap();
    }
    writer.finish().unwrap();
    path
}

#[test]
fn a_packed_world_comes_back_complete_without_its_lock() {
    let temp = tempfile::tempdir().unwrap();
    let world = temp.path().join("My World");
    fs::create_dir_all(world.join("region")).unwrap();
    fs::create_dir_all(world.join("datapacks")).unwrap();
    fs::write(world.join("level.dat"), "level").unwrap();
    fs::write(world.join("region/r.0.0.mca"), "chunks").unwrap();
    fs::write(world.join("session.lock"), "lock").unwrap();

    let archive = temp.path().join("My World.zip");
    let target = temp.path().join("target");
    pack_world(&world, &archive).unwrap();
    unpack_world(&archive, &target).unwrap();

    assert_eq!(fs::read_to_string(target.join("level.dat")).unwrap(), "level");
    assert_eq!(fs::read_to_string(target.join("region/r.0.0.mca")).unwrap(), "chunks");
    assert!(target.join("datapacks").is_dir());
    assert!(!target.join("session.lock").exists());
}

#[test]
fn a_world_is_found_at_the_top_and_inside_folders() {
    for (names, expected) in [
        (vec!["level.dat", "region/r.0.0.mca"], "region/r.0.0.mca"),
        (vec!["readme.txt", "a/b/level.dat", "a/b/data/x.dat"], "data/x.dat"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        unpack_world(&archive_with(temp.path(), &names), &target).unwrap();
        assert!(target.join("level.dat").is_file());
        assert!(target.join(expected).is_file());
        assert!(!target.join("readme.txt").exists());
    }
}

#[test]
fn archives_without_exactly_one_world_are_refused() {
    for names in [vec!["readme.txt"], vec!["a/level.dat", "b/level.dat"]] {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        assert!(unpack_world(&archive_with(temp.path(), &names), &target).is_err());
        assert!(!target.exists());
    }
}

#[test]
fn an_archive_cannot_write_outside_the_target() {
    let temp = tempfile::tempdir().unwrap();
    let archive = archive_with(temp.path(), &["level.dat", "../outside.txt"]);
    assert!(unpack_world(&archive, &temp.path().join("target")).is_err());
    assert!(!temp.path().join("outside.txt").exists());
}
