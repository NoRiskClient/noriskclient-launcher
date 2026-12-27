use noriskclient_launcher_v3_lib::minecraft::dto::forge_install_profile::ForgeInstallProfile;
use noriskclient_launcher_v3_lib::minecraft::modloader::patched_jar::{
    declared_patched_client_jar, declared_patched_client_sha1, processors_needed,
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
        },
        "processors": [
            {"jar": "net.minecraftforge:installertools:1.4.3", "outputs": {"{MOJMAPS}": "{MOJMAPS_SHA}"}},
            {"jar": "net.minecraftforge:binarypatcher:1.2.0", "outputs": outputs},
        ],
        "libraries": [],
    }))
    .unwrap()
}

#[test]
fn the_checksum_comes_from_the_processor_that_writes_the_jar() {
    let declared = install_profile(serde_json::json!({"{PATCHED}": "{PATCHED_SHA}"}));
    assert_eq!(declared_patched_client_sha1(&declared), Some("1a83ce5a"));

    let not_promised = install_profile(serde_json::Value::Null);
    assert_eq!(declared_patched_client_sha1(&not_promised), None);
}

#[tokio::test]
async fn a_jar_with_another_checksum_than_declared_is_patched_again() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("forge-client.jar");
    write_jar(&jar, &["net/minecraft/client/Minecraft.class"]);
    let sha1 = calculate_sha1_from_bytes(&std::fs::read(&jar).unwrap());

    assert!(!processors_needed(Some(&jar), Some(&sha1.to_uppercase()), "Forge").await);
    write_jar(&jar, &["net/minecraft/client/Other.class"]);
    assert!(processors_needed(Some(&jar), Some(&sha1), "Forge").await);
}

#[tokio::test]
async fn without_a_checksum_an_empty_or_damaged_jar_is_patched_again() {
    let dir = tempfile::tempdir().unwrap();
    let jar = dir.path().join("neoforge-client.jar");
    write_jar(&jar, &["net/minecraft/client/Minecraft.class"]);
    assert!(!processors_needed(Some(&jar), None, "NeoForge").await);

    let mut bytes = std::fs::read(&jar).unwrap();
    let position = bytes.windows(CLASS_CONTENT.len()).position(|part| part == CLASS_CONTENT).unwrap();
    bytes[position] ^= 0x80;
    std::fs::write(&jar, bytes).unwrap();
    assert!(processors_needed(Some(&jar), None, "NeoForge").await);

    write_jar(&jar, &[]);
    assert!(processors_needed(Some(&jar), None, "NeoForge").await);
}

#[tokio::test]
async fn a_missing_jar_is_patched() {
    let dir = tempfile::tempdir().unwrap();
    assert!(processors_needed(Some(&dir.path().join("missing.jar")), None, "Forge").await);
    assert!(processors_needed(None, None, "Forge").await);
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
