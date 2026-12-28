use std::fs;
use std::io::Write;
use std::path::Path;

use noriskclient_launcher_v3_lib::utils::local_mods::from_items;
use noriskclient_launcher_v3_lib::utils::profile_utils::LocalContentItem;

fn jar(dir: &Path, name: &str, id: &str) {
    fs::create_dir_all(dir).unwrap();
    let mut zip = zip::ZipWriter::new(fs::File::create(dir.join(name)).unwrap());
    zip.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
    zip.write_all(format!(r#"{{"id":"{id}"}}"#).as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn item(dir: &Path, name: &str, is_disabled: bool, id: Option<&str>) -> LocalContentItem {
    serde_json::from_value(serde_json::json!({
        "filename": name, "path_str": dir.join(name), "file_size": 0, "is_disabled": is_disabled,
        "is_directory": false, "content_type": "Mod", "id": id,
    }))
    .unwrap()
}

#[test]
fn only_switched_on_files_that_are_not_managed_by_the_launcher_count() {
    let root = tempfile::tempdir().unwrap();
    let mods = root.path().join("mods");
    let versioned = mods.join("nrc-1.21.11-fabric");
    jar(&mods, "client.jar", "client");
    jar(&versioned, "client.jar", "client");
    fs::write(mods.join("broken.jar"), "no zip").unwrap();
    fs::write(mods.join(".nrc-copied-mods"), "copied.jar").unwrap();

    let found = from_items(vec![
        item(&mods, "client.jar", false, None),
        item(&versioned, "client.jar", false, None),
        item(&mods, "broken.jar", false, None),
        item(&mods, "copied.jar", false, None),
        item(&mods, "off.jar", true, None),
        item(&mods, "from-the-profile.jar", false, Some("11111111-1111-4111-8111-111111111111")),
    ]);

    let paths: Vec<_> = found.iter().map(|m| (Path::new(&m.path), m.ids.clone())).collect();
    let client = vec!["client".to_string()];
    assert_eq!(
        paths,
        [
            (mods.join("client.jar").as_path(), client.clone()),
            (versioned.join("client.jar").as_path(), client),
            (mods.join("broken.jar").as_path(), vec![]),
        ]
    );
}
