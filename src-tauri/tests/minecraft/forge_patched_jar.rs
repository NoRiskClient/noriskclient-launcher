use noriskclient_launcher_v3_lib::minecraft::dto::forge_install_profile::ForgeInstallProfile;
use noriskclient_launcher_v3_lib::minecraft::modloader::patched_jar::{
    built_jars, declared_patched_client_jar, processors_needed, remove_built_jars, BuiltJar,
};
use noriskclient_launcher_v3_lib::utils::hash_utils::calculate_sha1_from_bytes;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

const CLASS_CONTENT: &[u8] = b"class bytes";

fn write_jar(path: &Path, classes: &[&str]) {
    let mut jar = zip::ZipWriter::new(File::create(path).unwrap());
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for class in classes {
        jar.start_file(*class, stored).unwrap();
        jar.write_all(CLASS_CONTENT).unwrap();
    }
    jar.finish().unwrap();
}

fn install_profile(outputs: serde_json::Value) -> ForgeInstallProfile {
    serde_json::from_value(serde_json::json!({
        "data": {
            "PATCHED": {"client": "[net.minecraftforge:forge:1.21.1-52.1.22:client]", "server": ""},
            "PATCHED_SHA": {"client": "'1a83ce5a'", "server": "'95003ff2'"},
            "MC_SLIM": {"client": "[net.minecraft:client:1.21.1:slim]", "server": ""},
            "MC_SRG": {"client": "[net.minecraft:client:1.21.1:srg]", "server": ""},
        },
        "processors": [
            {"jar": "net.minecraftforge:installertools:1.4.3", "outputs": {"{MOJMAPS}": "{MOJMAPS_SHA}"}},
            {"jar": "net.minecraftforge:binarypatcher:1.2.0", "outputs": outputs},
        ],
        "libraries": [],
    }))
    .unwrap()
}

fn built(path: &Path, sha1: Option<&str>) -> BuiltJar {
    BuiltJar { path: path.to_path_buf(), sha1: sha1.map(str::to_owned) }
}

#[test]
fn every_jar_the_game_loads_is_checked_with_the_checksum_of_the_processor_that_writes_it() {
    let patched = Path::new("libs/net/minecraftforge/forge/1.21.1-52.1.22/forge-1.21.1-52.1.22-client.jar");
    let renamed = Path::new("libs/net/minecraft/client/1.21.1/client-1.21.1-srg.jar");

    let declared = install_profile(serde_json::json!({"{PATCHED}": "{PATCHED_SHA}"}));
    assert_eq!(
        built_jars(&declared.data, &declared.processors, Path::new("libs")),
        [built(patched, Some("1a83ce5a")), built(renamed, None)]
    );

    let not_promised = install_profile(serde_json::Value::Null);
    assert_eq!(
        built_jars(&not_promised.data, &not_promised.processors, Path::new("libs")),
        [built(patched, None), built(renamed, None)]
    );
}

#[tokio::test]
async fn a_jar_with_another_checksum_than_declared_is_patched_again() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("forge-client.jar");
    write_jar(&jar, &["net/minecraft/client/Minecraft.class"]);
    let sha1 = calculate_sha1_from_bytes(&std::fs::read(&jar).unwrap());

    assert!(!processors_needed(&[built(&jar, Some(&sha1.to_uppercase()))], "Forge").await);
    write_jar(&jar, &["net/minecraft/client/Other.class"]);
    assert!(processors_needed(&[built(&jar, Some(&sha1))], "Forge").await);
}

#[tokio::test]
async fn without_a_checksum_an_empty_or_damaged_jar_is_patched_again() {
    let dir = tempfile::tempdir().unwrap();
    let patched = dir.path().join("neoforge-client.jar");
    let renamed = dir.path().join("client-srg.jar");
    let jars = [built(&patched, None), built(&renamed, None)];
    write_jar(&patched, &["net/minecraft/client/Minecraft.class"]);
    write_jar(&renamed, &["net/minecraft/client/Minecraft.class"]);
    assert!(!processors_needed(&jars, "NeoForge").await);

    let mut bytes = std::fs::read(&renamed).unwrap();
    let position = bytes.windows(CLASS_CONTENT.len()).position(|part| part == CLASS_CONTENT).unwrap();
    bytes[position] ^= 0x80;
    std::fs::write(&renamed, bytes).unwrap();
    assert!(processors_needed(&jars, "NeoForge").await);

    write_jar(&renamed, &[]);
    assert!(processors_needed(&jars, "NeoForge").await);
}

#[tokio::test]
async fn a_missing_jar_is_patched() {
    let dir = tempfile::tempdir().unwrap();
    let patched = dir.path().join("forge-client.jar");
    write_jar(&patched, &["net/minecraft/client/Minecraft.class"]);
    let missing = dir.path().join("missing.jar");

    assert!(processors_needed(&[built(&patched, None), built(&missing, None)], "Forge").await);
    assert!(processors_needed(&[], "Forge").await);
}

#[tokio::test]
async fn a_repair_removes_the_built_jars_of_this_minecraft_version_only() {
    let dir = tempfile::tempdir().unwrap();
    let built = dir.path().join("net/minecraft/client");
    for version in ["1.20.1", "1.20.1-20230612.114412", "1.20-20230608.053357", "1.20.10"] {
        std::fs::create_dir_all(built.join(version)).unwrap();
        write_jar(&built.join(version).join("srg.jar"), &["net/minecraft/client/Minecraft.class"]);
    }

    remove_built_jars(dir.path(), "1.20.1").await.unwrap();

    assert!(!built.join("1.20.1").exists());
    assert!(!built.join("1.20.1-20230612.114412").exists());
    assert!(built.join("1.20-20230608.053357/srg.jar").exists());
    assert!(built.join("1.20.10/srg.jar").exists());
}

#[tokio::test]
async fn a_repair_without_built_jars_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    remove_built_jars(dir.path(), "1.20.1").await.unwrap();
}

#[test]
fn a_classifier_is_part_of_the_file_name() {
    assert_eq!(
        declared_patched_client_jar("[net.minecraftforge:forge:1.20.1-47.4.5:client]"),
        Some(PathBuf::from(
            "net/minecraftforge/forge/1.20.1-47.4.5/forge-1.20.1-47.4.5-client.jar"
        ))
    );
    assert_eq!(
        declared_patched_client_jar("[net.neoforged:neoforge:21.1.200:client]"),
        Some(PathBuf::from("net/neoforged/neoforge/21.1.200/neoforge-21.1.200-client.jar"))
    );
}

#[test]
fn neoforge_from_21_10_declares_a_coordinate_without_classifier() {
    assert_eq!(
        declared_patched_client_jar(" [net.neoforged:minecraft-client-patched:21.10.64] "),
        Some(PathBuf::from(
            "net/neoforged/minecraft-client-patched/21.10.64/minecraft-client-patched-21.10.64.jar"
        ))
    );
}

#[test]
fn a_value_that_is_no_coordinate_names_no_jar() {
    assert_eq!(declared_patched_client_jar("/data/client.lzma"), None);
    assert_eq!(declared_patched_client_jar("[net.neoforged:neoforge]"), None);
}
