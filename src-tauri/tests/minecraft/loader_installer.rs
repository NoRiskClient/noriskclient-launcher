use noriskclient_launcher_v3_lib::minecraft::downloads::loader_installer_download::{
    installer_targets, FORGE_INSTALLER, NEOFORGE_INSTALLER,
};
use std::path::{Path, PathBuf};

fn targets(name: &str) -> Vec<PathBuf> {
    installer_targets(name, Path::new("installer"), Path::new("libraries"))
}

#[test]
fn data_files_stay_beside_the_installer() {
    assert_eq!(targets("data/client.lzma"), [Path::new("installer/data/client.lzma")]);
}

#[test]
fn maven_files_go_to_the_libraries() {
    assert_eq!(
        targets("maven/net/neoforged/neoforge/21.1.1/neoforge-21.1.1.jar"),
        [
            PathBuf::from("libraries/net/neoforged/neoforge/21.1.1/neoforge-21.1.1.jar"),
            PathBuf::from("installer/neoforge-21.1.1.jar"),
        ]
    );
}

#[test]
fn every_jar_is_also_placed_flat_beside_the_installer() {
    assert_eq!(targets("data/patcher.jar"), [
        PathBuf::from("installer/data/patcher.jar"),
        PathBuf::from("installer/patcher.jar"),
    ]);
    assert_eq!(targets("binpatch.jar"), [PathBuf::from("installer/binpatch.jar")]);
}

#[test]
fn folders_and_other_entries_are_not_extracted() {
    assert!(targets("data/").is_empty());
    assert!(targets("version.json").is_empty());
    assert!(targets("META-INF/MANIFEST.MF").is_empty());
}

#[test]
fn entries_that_climb_out_of_their_folder_are_ignored() {
    assert!(targets("data/../../evil.txt").is_empty());
    assert!(targets("maven/../../evil.jar").is_empty());
    assert!(targets("maven/C:/evil.jar").is_empty());
    assert!(targets("../evil.jar").is_empty());
}

#[test]
fn installers_resolve_to_their_maven_paths() {
    assert_eq!(
        FORGE_INSTALLER.artifact_path("1.20.1-47.4.5", "installer"),
        "net/minecraftforge/forge/1.20.1-47.4.5/forge-1.20.1-47.4.5-installer.jar"
    );
    assert_eq!(
        NEOFORGE_INSTALLER.artifact_path("21.1.200", "client"),
        "net/neoforged/neoforge/21.1.200/neoforge-21.1.200-client.jar"
    );
}
