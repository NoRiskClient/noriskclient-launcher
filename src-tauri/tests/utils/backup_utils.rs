use noriskclient_launcher_v3_lib::config::standard_meta_dir;
use noriskclient_launcher_v3_lib::utils::backup_utils::{get_backup_root, move_backups};
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, SystemTime};

const PROFILES: &str = "profiles/profiles.json.1700000000.abc.backup";
const DATABASE: &str = "db/app.db.1700000000.v0.6.33";

fn write(root: &Path, name: &str, content: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn backups_survive_deleting_the_meta_folder() {
    assert!(!get_backup_root().starts_with(standard_meta_dir()));
}

#[tokio::test]
async fn existing_backups_move_with_their_age_and_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("meta/backups"), dir.path().join("backups"));
    write(&old, PROFILES, "[1]");
    write(&old, &format!("{PROFILES}.meta"), "file_size=3");
    write(&old, DATABASE, "db");
    write(&old, "sync/options.txt.1700000000.abc.backup", "fov:0");
    let age = SystemTime::now() - Duration::from_secs(40 * 24 * 3600);
    File::options().write(true).open(old.join(PROFILES)).unwrap().set_modified(age).unwrap();

    assert_eq!(move_backups(&old, &new).await, 4);

    assert_eq!(fs::read_to_string(new.join(PROFILES)).unwrap(), "[1]");
    assert_eq!(fs::metadata(new.join(PROFILES)).unwrap().modified().unwrap(), age);
    assert_eq!(fs::read_to_string(new.join(DATABASE)).unwrap(), "db");
    assert!(!old.exists());
    assert_eq!(move_backups(&old, &new).await, 0);
}

#[tokio::test]
async fn moving_backups_leaves_other_files_and_newer_backups_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("games/backups"), dir.path().join("backups"));
    write(&old, "holiday.zip", "mine");
    write(&old, "profiles/notes.txt", "mine");
    write(&old, PROFILES, "old");
    write(&new, PROFILES, "new");

    assert_eq!(move_backups(&old, &new).await, 0);

    assert_eq!(fs::read_to_string(old.join("holiday.zip")).unwrap(), "mine");
    assert_eq!(fs::read_to_string(old.join("profiles/notes.txt")).unwrap(), "mine");
    assert_eq!(fs::read_to_string(new.join(PROFILES)).unwrap(), "new");
}
