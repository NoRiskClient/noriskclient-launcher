use noriskclient_launcher_v3_lib::utils::world_archive::{export_world, unpack_world, unpack_worlds, unpacked_worlds_size};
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

    let target = temp.path().join("target");
    let archive = export_world(&world, "My World", temp.path()).unwrap();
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
fn a_world_that_contains_a_backup_of_itself_is_unpacked_as_one_world() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("target");
    let names = ["Castle/backup/level.dat", "Castle/level.dat", "readme.txt"];
    let archive = archive_with(temp.path(), &names);
    unpack_world(&archive, &target).unwrap();

    assert_eq!(fs::read_to_string(target.join("level.dat")).unwrap(), "Castle/level.dat");
    assert!(target.join("backup/level.dat").is_file());
    let unpacked = "Castle/backup/level.dat".len() + "Castle/level.dat".len();
    assert_eq!(unpacked_worlds_size(&archive).unwrap(), unpacked as u64);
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
fn every_world_of_an_archive_is_unpacked_under_its_own_name() {
    let temp = tempfile::tempdir().unwrap();
    let names = [
        "saves/Castle/level.dat",
        "saves/Castle/backup/level.dat",
        "saves/Castle 2/level.dat",
        "saves/Castle 2/region/r.0.0.mca",
        "saves/notes.txt",
        "old/Castle/level.dat",
    ];
    let archive = archive_with(temp.path(), &names);
    let worlds = unpack_worlds(&archive, &temp.path().join("target")).unwrap();

    let found: Vec<_> = worlds
        .iter()
        .map(|world| (world.name.as_str(), fs::read_to_string(world.path.join("level.dat")).unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            ("Castle", "old/Castle/level.dat".to_string()),
            ("Castle", "saves/Castle/level.dat".to_string()),
            ("Castle 2", "saves/Castle 2/level.dat".to_string()),
        ]
    );
    assert!(worlds[1].path.join("backup/level.dat").is_file());
    assert!(worlds[2].path.join("region/r.0.0.mca").is_file());
    let unpacked: usize = names.iter().filter(|name| !name.ends_with("notes.txt")).map(|name| name.len()).sum();
    assert_eq!(unpacked_worlds_size(&archive).unwrap(), unpacked as u64);
}

#[test]
fn an_archive_cannot_write_outside_the_target() {
    let temp = tempfile::tempdir().unwrap();
    let archive = archive_with(temp.path(), &["level.dat", "../outside.txt"]);
    assert!(unpack_world(&archive, &temp.path().join("target")).is_err());
    assert!(!temp.path().join("outside.txt").exists());
}

#[test]
fn a_second_world_of_the_same_name_keeps_the_first_export() {
    let temp = tempfile::tempdir().unwrap();
    let exports = temp.path().join("exports");
    fs::create_dir_all(&exports).unwrap();
    for (profile, name) in [("a", "World.zip"), ("b", "World (2).zip"), ("c", "World (3).zip")] {
        let world = temp.path().join(profile).join("World");
        fs::create_dir_all(&world).unwrap();
        fs::write(world.join("level.dat"), profile).unwrap();
        assert_eq!(export_world(&world, "World", &exports).unwrap(), exports.join(name));
    }

    let target = temp.path().join("target");
    unpack_world(&exports.join("World.zip"), &target).unwrap();
    assert_eq!(fs::read_to_string(target.join("level.dat")).unwrap(), "a");
    assert_eq!(fs::read_dir(&exports).unwrap().count(), 3);
}
