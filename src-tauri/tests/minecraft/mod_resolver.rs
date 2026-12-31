use noriskclient_launcher_v3_lib::minecraft::downloads::mod_resolver::*;
use noriskclient_launcher_v3_lib::state::profile_state::{Mod, ModLoader, ModSource};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn jar_with(dir: &Path, name: &str, entries: &[&str]) -> PathBuf {
    let path = dir.join(name);
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    for entry in entries {
        zip.start_file(*entry, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"{}").unwrap();
    }
    zip.finish().unwrap();
    path
}

const DH: &str = "DistantHorizons-3.3.3-1.21.1-fabric-neoforge.jar";
const BOTH: &[&str] = &["fabric.mod.json", "META-INF/neoforge.mods.toml"];

#[allow(deprecated)]
fn dh_mod(associated_loader: Option<ModLoader>, mod_loaders: Vec<ModLoader>) -> Mod {
    Mod {
        id: Uuid::new_v4(),
        source: ModSource::Modrinth {
            project_id: "uCdwusMi".to_string(),
            version_id: "dh".to_string(),
            file_name: DH.to_string(),
            download_url: String::new(),
            file_hash_sha1: None,
        },
        enabled: true,
        display_name: Some("Distant Horizons".to_string()),
        version: None,
        game_versions: Some(vec!["1.21.1".to_string()]),
        file_name_override: None,
        associated_loader,
        mod_loaders,
        modpack_origin: None,
        updates_enabled: true,
        force_include_versions: Vec::new(),
        extra: Default::default(),
    }
}

async fn resolve_on_neoforge(entry: &Mod, cache: &Path) -> (ModOutcome, usize) {
    resolve_for(entry, &[ModLoader::NeoForge], cache).await
}

async fn resolve_for(entry: &Mod, loaders: &[ModLoader], cache: &Path) -> (ModOutcome, usize) {
    let mut final_mods = HashMap::new();
    let outcome = resolve_profile_mod(
        entry,
        loaders,
        "1.21.1",
        &cache.to_path_buf(),
        &mut final_mods,
        false,
    )
    .await;
    (outcome, final_mods.len())
}

#[test]
fn parse_all_keeps_order_and_drops_unknown_and_duplicates() {
    assert_eq!(
        ModLoader::parse_all(&["minecraft", "fabric", "NeoForge", "fabric"]),
        vec![ModLoader::Fabric, ModLoader::NeoForge]
    );
    assert!(ModLoader::parse_all::<&str>(&[]).is_empty());
}

#[test]
fn mod_loaders_win_over_the_legacy_tag() {
    let legacy = dh_mod(Some(ModLoader::Fabric), Vec::new());
    assert_eq!(legacy.supports_loader(ModLoader::NeoForge), Some(false));
    assert_eq!(dh_mod(None, Vec::new()).supports_loader(ModLoader::NeoForge), None);

    let mut entry = dh_mod(Some(ModLoader::Fabric), Vec::new());
    entry.set_mod_loaders(vec![ModLoader::Fabric, ModLoader::NeoForge]);
    assert_eq!(entry.supports_loader(ModLoader::NeoForge), Some(true));
    assert_eq!(entry.primary_loader(), Some(ModLoader::Fabric));
}

#[test]
fn a_tag_changed_by_an_older_launcher_overrides_a_stale_list() {
    let entry = dh_mod(
        Some(ModLoader::Forge),
        vec![ModLoader::Fabric, ModLoader::NeoForge],
    );
    assert!(entry.known_mod_loaders().is_none());
    assert_eq!(entry.supports_loader(ModLoader::NeoForge), Some(false));
    assert_eq!(entry.supports_loader(ModLoader::Forge), Some(true));
    assert_eq!(entry.primary_loader(), Some(ModLoader::Forge));
}

#[test]
fn setting_loaders_keeps_the_legacy_tag_in_step() {
    let mut entry = dh_mod(Some(ModLoader::Fabric), Vec::new());
    entry.set_mod_loaders(Vec::new());
    assert_eq!(entry.supports_loader(ModLoader::Fabric), None);

    entry.set_mod_loaders_with_primary(
        vec![ModLoader::Fabric, ModLoader::NeoForge],
        ModLoader::NeoForge,
    );
    assert_eq!(entry.known_mod_loaders(), Some(&[ModLoader::NeoForge, ModLoader::Fabric][..]));

    entry.set_mod_loaders_with_primary(vec![ModLoader::Fabric], ModLoader::Forge);
    assert_eq!(entry.known_mod_loaders(), Some(&[ModLoader::Forge, ModLoader::Fabric][..]));
}

#[tokio::test]
async fn a_stale_list_is_read_again_from_the_jar() {
    let dir = tempfile::tempdir().unwrap();
    jar_with(dir.path(), DH, BOTH);
    let (outcome, delivered) = resolve_on_neoforge(
        &dh_mod(Some(ModLoader::Fabric), vec![ModLoader::Forge]),
        dir.path(),
    )
    .await;
    assert_eq!(outcome.status, ModResolutionStatus::Included);
    assert_eq!(outcome.jar_loaders, vec![ModLoader::Fabric, ModLoader::NeoForge]);
    assert_eq!(delivered, 1);
}

#[tokio::test]
async fn jar_loaders_reads_every_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let all = jar_with(
        dir.path(),
        "all.jar",
        &[
            "fabric.mod.json",
            "quilt.mod.json",
            "META-INF/mods.toml",
            "META-INF/neoforge.mods.toml",
        ],
    );
    assert_eq!(jar_loaders(&all).await, ModLoader::MODDED.to_vec());
    let dh = jar_with(dir.path(), DH, BOTH);
    assert_eq!(jar_loaders(&dh).await, vec![ModLoader::Fabric, ModLoader::NeoForge]);
    assert!(jar_loaders(&dir.path().join("missing.jar")).await.is_empty());
}

#[tokio::test]
async fn legacy_fabric_tag_loads_on_neoforge_and_remembers_the_jar() {
    let dir = tempfile::tempdir().unwrap();
    jar_with(dir.path(), DH, BOTH);
    let (outcome, delivered) =
        resolve_on_neoforge(&dh_mod(Some(ModLoader::Fabric), Vec::new()), dir.path()).await;
    assert_eq!(outcome.status, ModResolutionStatus::Included);
    assert_eq!(outcome.jar_loaders, vec![ModLoader::Fabric, ModLoader::NeoForge]);
    assert_eq!(delivered, 1);
}

#[tokio::test]
async fn stored_mod_loaders_decide_without_the_jar() {
    let dir = tempfile::tempdir().unwrap();
    jar_with(dir.path(), DH, BOTH);
    let (outcome, delivered) =
        resolve_on_neoforge(&dh_mod(None, vec![ModLoader::Fabric]), dir.path()).await;
    assert_eq!(outcome.status, ModResolutionStatus::LoaderMismatch);
    assert!(outcome.jar_loaders.is_empty());
    assert_eq!(delivered, 0);

    let (outcome, delivered) = resolve_on_neoforge(
        &dh_mod(None, vec![ModLoader::Fabric, ModLoader::NeoForge]),
        dir.path(),
    )
    .await;
    assert_eq!(outcome.status, ModResolutionStatus::Included);
    assert!(outcome.jar_loaders.is_empty());
    assert_eq!(delivered, 1);
}

#[tokio::test]
async fn legacy_fabric_only_jar_is_skipped_and_remembered() {
    let dir = tempfile::tempdir().unwrap();
    jar_with(dir.path(), DH, &["fabric.mod.json"]);
    let (outcome, delivered) =
        resolve_on_neoforge(&dh_mod(Some(ModLoader::Fabric), Vec::new()), dir.path()).await;
    assert_eq!(outcome.status, ModResolutionStatus::LoaderMismatch);
    assert_eq!(outcome.jar_loaders, vec![ModLoader::Fabric]);
    assert_eq!(delivered, 0);
}

#[tokio::test]
async fn fabric_mod_is_kept_when_connector_accepts_fabric() {
    let cache = tempfile::tempdir().unwrap();
    jar_with(cache.path(), DH, &["fabric.mod.json"]);
    let with_connector = [ModLoader::NeoForge, ModLoader::Fabric];

    for entry in [dh_mod(Some(ModLoader::Fabric), vec![ModLoader::Fabric]), dh_mod(None, Vec::new())] {
        let (outcome, kept) = resolve_for(&entry, &with_connector, cache.path()).await;
        assert_eq!((outcome.status, kept), (ModResolutionStatus::Included, 1));
        let (_, kept) = resolve_on_neoforge(&entry, cache.path()).await;
        assert_eq!(kept, 0);
    }
}

fn fabric_api(version: &str) -> Mod {
    let mut entry = dh_mod(None, vec![ModLoader::Fabric]);
    entry.version = Some(version.to_string());
    entry.source = ModSource::Modrinth {
        project_id: "P7dR8mSH".to_string(),
        version_id: version.to_string(),
        file_name: format!("{version}.jar"),
        download_url: String::new(),
        file_hash_sha1: None,
    };
    entry
}

async fn loaded_from(entries: &[Mod]) -> String {
    let cache = tempfile::tempdir().unwrap();
    for entry in entries {
        jar_with(cache.path(), &format!("{}.jar", entry.version.as_ref().unwrap()), &["fabric.mod.json"]);
    }
    let mut final_mods = HashMap::new();
    let outcomes = resolve_mod_list(
        entries,
        &[ModLoader::Fabric],
        "1.21.1",
        &cache.path().to_path_buf(),
        &mut final_mods,
        false,
    )
    .await;
    assert_eq!(outcomes.len(), entries.len());
    assert_eq!(final_mods.len(), 1);
    final_mods.into_values().next().unwrap().filename
}

#[tokio::test]
async fn the_newest_version_of_a_mod_is_loaded_in_any_order() {
    for (older, newer) in [
        ("0.161.0+26.2", "0.161.2+26.2"),
        ("mc1.21.1-0.6.9-fabric", "mc1.21.1-0.6.13-fabric"),
        ("4.9.9.9", "4.9.9.10"),
    ] {
        let expected = format!("{newer}.jar");
        assert_eq!(loaded_from(&[fabric_api(older), fabric_api(newer)]).await, expected);
        assert_eq!(loaded_from(&[fabric_api(newer), fabric_api(older)]).await, expected);
    }
}

#[tokio::test]
async fn a_newer_version_that_is_not_loaded_does_not_replace_the_older_one() {
    let mut switched_off = fabric_api("0.161.2+26.2");
    switched_off.enabled = false;
    let mut other_minecraft = fabric_api("0.161.2+26.2");
    other_minecraft.game_versions = Some(vec!["26.2".to_string()]);
    for skipped in [switched_off, other_minecraft] {
        assert_eq!(
            loaded_from(&[skipped, fabric_api("0.161.0+26.2")]).await,
            "0.161.0+26.2.jar"
        );
    }
}

#[tokio::test]
async fn versions_that_cannot_be_compared_keep_the_last_entry() {
    let entries = [fabric_api("release-7"), fabric_api("0.161.0+26.2")];
    assert_eq!(loaded_from(&entries).await, "0.161.0+26.2.jar");
}

#[tokio::test]
async fn connector_is_recognised_by_its_content() {
    let dir = tempfile::tempdir().unwrap();
    let service = &["org/sinytra/connector/locator/ConnectorLocator.class"];
    assert!(is_sinytra_connector(&jar_with(dir.path(), "Connector-1.0.0.jar", service)).await);
    assert!(!is_sinytra_connector(&jar_with(dir.path(), "connectors.jar", BOTH)).await);
    assert!(!is_sinytra_connector(&dir.path().join("connector-missing.jar")).await);
}

#[tokio::test]
async fn only_mods_in_the_mod_list_are_loaded() {
    let cache = tempfile::tempdir().unwrap();
    for (file, entries, status) in [
        ("world.zip", &["Skyblock/level.dat", "Skyblock/region/r.0.0.mca"][..], ModResolutionStatus::UnsupportedSource),
        ("Textures-6.0-1.13+.zip", &["pack.mcmeta", "assets/minecraft/a.png"][..], ModResolutionStatus::UnsupportedSource),
        ("shaders.zip", &["shaders/final.fsh"][..], ModResolutionStatus::UnsupportedSource),
        ("data.zip", &["pack.mcmeta", "data/minecraft/a.json"][..], ModResolutionStatus::UnsupportedSource),
        ("mod-without-info.zip", &["pack.mcmeta", "assets/a/b.png", "OldMod.class"][..], ModResolutionStatus::Included),
        ("old-mod.zip", &["mcmod.info", "OldMod.class"][..], ModResolutionStatus::Included),
        ("map-mod.jar", &["fabric.mod.json", "template/level.dat"][..], ModResolutionStatus::Included),
    ] {
        jar_with(cache.path(), file, entries);
        let mut entry = dh_mod(None, vec![ModLoader::NeoForge]);
        if let ModSource::Modrinth { file_name, .. } = &mut entry.source {
            *file_name = file.to_string();
        }
        let (outcome, loaded) = resolve_on_neoforge(&entry, cache.path()).await;
        assert_eq!(outcome.status, status, "{file}");
        assert_eq!(loaded, usize::from(status == ModResolutionStatus::Included), "{file}");
    }
}
