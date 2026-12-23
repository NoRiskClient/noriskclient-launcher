use flate2::{write::GzEncoder, Compression};
use noriskclient_launcher_v3_lib::state::profile_state::ModLoader;
use noriskclient_launcher_v3_lib::utils::orphaned_profiles::{find, keep_installed_mods, version_from_log};
use std::fs;
use std::io::Write;
use std::path::Path;

fn write(root: &Path, name: &str, content: &[u8]) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn level_dat(version: &str) -> Vec<u8> {
    let nbt = fastnbt::to_bytes(&fastnbt::nbt!({ "Data": { "Version": { "Name": version } } })).unwrap();
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(&nbt).unwrap();
    gzip.finish().unwrap()
}

#[tokio::test]
async fn only_folders_without_a_profile_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for file in [
        "Known/options.txt",
        "Lost/options.txt",
        "packs/inner/options.txt",
        "groups/pvp/options.txt",
        "groups/used/options.txt",
        "noriskclient/new/options.txt",
        ".import-1/options.txt",
        "loose.txt",
    ] {
        write(root, file, b"fov:0");
    }
    fs::create_dir_all(root.join("Empty")).unwrap();
    let known = vec![root.join("Known"), root.join("packs/inner"), root.join("groups/used")];

    let folders: Vec<String> = find(root.to_path_buf(), known).await.unwrap().into_iter().map(|orphan| orphan.folder).collect();

    assert_eq!(folders, ["Lost", "groups/pvp"]);
}

#[tokio::test]
async fn the_version_comes_from_the_folder_where_possible() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a-log/logs/latest.log", b"[main/INFO]: Loading Minecraft 1.21.11 with Fabric Loader 0.18.1");
    fs::create_dir_all(root.join("a-log/mods/nrc-1.20.1-forge")).unwrap();
    fs::create_dir_all(root.join("b-mods/mods/nrc-1.21.1-neoforge-ab12")).unwrap();
    write(root, "c-world/saves/World/level.dat", &level_dat("1.20.4"));
    write(root, "d-unknown/options.txt", b"fov:0");

    let found: Vec<_> = find(root.to_path_buf(), Vec::new())
        .await
        .unwrap()
        .into_iter()
        .map(|orphan| (orphan.game_version, orphan.loader))
        .collect();

    assert_eq!(
        found,
        [
            (Some("1.21.11".to_string()), Some(ModLoader::Fabric)),
            (Some("1.21.1".to_string()), Some(ModLoader::NeoForge)),
            (Some("1.20.4".to_string()), None),
            (None, None),
        ]
    );
}

#[test]
fn every_loader_is_read_from_its_log() {
    for (log, version, loader) in [
        ("Loading Minecraft 24w14a with Quilt Loader 0.26.0", "24w14a", ModLoader::Quilt),
        ("ModLauncher running: args [--version, 1.20.1, --launchTarget, forgeclient, --fml.forgeVersion, 47.4.0, --fml.mcVersion, 1.20.1, --fml.forgeGroup, net.minecraftforge]", "1.20.1", ModLoader::Forge),
        ("ModLauncher running: args [--version, 1.21.1, --fml.neoForgeVersion, 21.1.200, --fml.mcVersion, 1.21.1]", "1.21.1", ModLoader::NeoForge),
        ("Forge Mod Loader version 14.23.5.2860 for Minecraft 1.12.2 loading", "1.12.2", ModLoader::Forge),
    ] {
        assert_eq!(version_from_log(log), Some((version.to_string(), loader)));
    }
    assert_eq!(version_from_log("Setting user: Player"), None);
}

#[tokio::test]
async fn quilt_keeps_its_mods_where_the_launch_does_not_clear_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "mods/sodium.jar", b"jar");
    write(root, "mods/zoom.jar.disabled", b"jar");
    write(root, "mods/readme.txt", b"text");

    keep_installed_mods(root, ModLoader::Quilt).await.unwrap();

    assert!(root.join("custom_mods/sodium.jar").is_file());
    assert!(root.join("custom_mods/zoom.jar.disabled").is_file());
    assert!(root.join("mods/readme.txt").is_file());
}

#[tokio::test]
async fn copied_mods_of_old_forge_are_no_longer_removed_at_launch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "mods/minimap.jar", b"jar");
    write(root, "mods/.nrc-copied-mods", b"minimap.jar");

    keep_installed_mods(root, ModLoader::Forge).await.unwrap();

    assert!(root.join("mods/minimap.jar").is_file());
    assert!(!root.join("mods/.nrc-copied-mods").exists());
}
