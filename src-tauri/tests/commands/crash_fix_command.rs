use noriskclient_launcher_v3_lib::commands::crash_fix_command::{add_dependents, enabled_copies, local_mods_of, pick_conflict_target, pick_update_target, ModCopies, SkipReason, SwitchedOnMod};
use noriskclient_launcher_v3_lib::integrations::unified_mod::{ModPlatform, UnifiedVersion, UnifiedVersionFile, UnifiedVersionType};
use noriskclient_launcher_v3_lib::state::profile_state::{Mod, Profile};
use noriskclient_launcher_v3_lib::sync::profile_mods::{ProfileSyncModStatus, ProfileSyncPackMod};
use noriskclient_launcher_v3_lib::utils::local_mods::LocalMod;
use noriskclient_launcher_v3_lib::utils::mod_config::ModLinks;
use uuid::Uuid;

fn version(number: &str, mc: &str, date: &str) -> UnifiedVersion {
    UnifiedVersion {
        id: format!("{number}@{mc}"),
        project_id: String::new(),
        source: ModPlatform::Modrinth,
        name: String::new(),
        version_number: number.to_string(),
        changelog: None,
        dependencies: Vec::new(),
        game_versions: vec![mc.to_string()],
        loaders: Vec::new(),
        files: Vec::new(),
        date_published: date.to_string(),
        downloads: 0,
        release_type: UnifiedVersionType::Release,
        url: String::new(),
    }
}

fn curseforge_version(title: &str, filename: &str, date: &str) -> UnifiedVersion {
    let file = UnifiedVersionFile {
        filename: filename.to_string(),
        url: String::new(),
        size: 0,
        hashes: Default::default(),
        primary: true,
        fingerprint: None,
    };
    UnifiedVersion {
        id: title.to_string(),
        source: ModPlatform::CurseForge,
        name: title.to_string(),
        files: vec![file],
        ..version(title, "1.20.1", date)
    }
}

fn picked(versions: &[UnifiedVersion], want: Option<&str>, mc: &str) -> Option<String> {
    pick_update_target(versions, want, mc).map(|v| v.id.clone())
}

#[test]
fn update_only_installs_builds_for_the_profiles_minecraft() {
    let versions = [
        version("1.12.3+26.4-fabric", "26.4", "2026-12-06"),
        version("1.12.3+26.3-fabric", "26.3", "2026-12-05"),
        version("1.12.30+26.3-fabric", "26.3", "2026-12-04"),
        version("2.0", "26.4", "2026-12-03"),
        version("2.0", "26.3", "2026-12-02"),
    ];
    assert_eq!(picked(&versions, Some("1.12.3"), "26.3").as_deref(), Some("1.12.3+26.3-fabric@26.3"));
    assert_eq!(picked(&versions, Some("2.0"), "26.3").as_deref(), Some("2.0@26.3"));
    assert_eq!(picked(&versions, Some("9.9"), "26.3").as_deref(), Some("1.12.3+26.3-fabric@26.3"));
    assert_eq!(picked(&versions, None, "26.2"), None);
}

#[test]
fn update_finds_the_wanted_version_in_curseforge_names() {
    let versions = [
        curseforge_version("Rails 1.7.5 Forge 1.20.1", "Rails-1.7.5-forge-mc1.20.1.jar", "2026-12-07"),
        curseforge_version("Rails 1.7.4-beta Forge 1.20.1", "Rails-1.7.4-beta-forge-mc1.20.1.jar", "2026-12-06"),
        curseforge_version("Rails 1.7.4 Forge 1.20.1", "Rails-1.7.4-forge-mc1.20.1.jar", "2026-12-05"),
        curseforge_version("Winter update", "rails-1.20.1-forge-15.3.0.4.jar", "2026-12-04"),
        curseforge_version("[1.20.1] v1.6", "rails.jar", "2026-12-03"),
    ];
    let pick = |want: &str| picked(&versions, Some(want), "1.20.1");
    assert_eq!(pick("1.7.4+forge-mc1.20.1").as_deref(), Some("Rails 1.7.4 Forge 1.20.1"));
    assert_eq!(pick("1.7.4-beta+forge-mc1.20.1").as_deref(), Some("Rails 1.7.4-beta Forge 1.20.1"));
    assert_eq!(pick("mc1.20.1-1.7.4-forge").as_deref(), Some("Rails 1.7.4 Forge 1.20.1"));
    assert_eq!(pick("15.3.0.4").as_deref(), Some("Winter update"));
    assert_eq!(pick("1.6").as_deref(), Some("[1.20.1] v1.6"));
    assert_eq!(pick("15.3").as_deref(), Some("Rails 1.7.5 Forge 1.20.1"));
}

#[test]
fn conflict_without_a_change_names_the_reason() {
    let versions = [version("1.0", "26.3", "2026-12-01"), version("2.0", "26.3", "2026-12-02")];
    let id = |number: &str| format!("{number}@26.3");
    assert_eq!(pick_conflict_target(&versions, &id("1.0"), false).unwrap().id, id("2.0"));
    assert_eq!(pick_conflict_target(&versions, &id("2.0"), true).unwrap().id, id("1.0"));
    assert_eq!(pick_conflict_target(&versions, &id("2.0"), false).unwrap_err(), SkipReason::UpToDate);
    assert_eq!(pick_conflict_target(&versions, &id("1.0"), true).unwrap_err(), SkipReason::NoVersion);
    assert_eq!(pick_conflict_target(&[], &id("1.0"), false).unwrap_err(), SkipReason::NoVersion);
}

fn profile(mods: Vec<Mod>) -> Profile {
    let mut profile: Profile = serde_json::from_value(serde_json::json!({
        "id": Uuid::new_v4(),
        "name": "Test",
        "path": "Test",
        "game_version": "1.20.1",
        "loader": "fabric",
    }))
    .unwrap();
    profile.mods = mods;
    profile
}

fn profile_mod(name: &str, source: serde_json::Value, enabled: bool) -> Mod {
    serde_json::from_value(serde_json::json!({
        "id": Uuid::new_v4(),
        "display_name": name,
        "enabled": enabled,
        "source": source,
    }))
    .unwrap()
}

fn local(file: &str) -> serde_json::Value {
    serde_json::json!({ "type": "local", "file_name": file })
}

fn curseforge(file: &str) -> serde_json::Value {
    serde_json::json!({
        "type": "curse_forge",
        "project_id": "1",
        "file_id": "2",
        "file_name": file,
        "download_url": "https://example.invalid/mod.jar",
    })
}

fn sync_mod(name: &str, project_id: Option<&str>, filename: &str, status: ProfileSyncModStatus) -> ProfileSyncPackMod {
    ProfileSyncPackMod {
        pack_id: Uuid::new_v4(),
        pack_name: "Pack".to_string(),
        pack_icon: None,
        mod_id: None,
        mod_key: format!("jar:{filename}"),
        display_name: name.to_string(),
        platform: project_id.map(|_| "modrinth".to_string()),
        project_id: project_id.map(str::to_string),
        version_id: None,
        version_name: None,
        filename: Some(filename.to_string()),
        pinned: false,
        status,
        shadowed_by_pack: None,
    }
}

fn sync_keys(mods: &[&ProfileSyncPackMod]) -> Vec<(Uuid, String)> {
    mods.iter().map(|entry| (entry.pack_id, entry.mod_key.clone())).collect()
}

#[test]
fn disabling_a_mod_covers_every_sync_pack_that_brings_it() {
    use ProfileSyncModStatus::{Active, ExcludedHere, Shadowed};
    let packs = [
        sync_mod("veinminer-fabric-1.2.jar", None, "veinminer-fabric-1.2.jar", Active),
        sync_mod("veinminer-fabric-1.2.jar", None, "veinminer-fabric-1.2.jar", Active),
        sync_mod("VeinMiner", Some("vein"), "VeinMiner-1.3.jar", Shadowed),
        sync_mod("veinminer-fabric-1.1.jar", None, "veinminer-fabric-1.1.jar", ExcludedHere),
        sync_mod("Lithium", Some("lithium"), "lithium-fabric-0.11.jar", Active),
    ];

    let copies = enabled_copies(&profile(Vec::new()), &packs, Vec::new(), "veinminer").unwrap();

    assert!(copies.mod_ids.is_empty());
    assert_eq!(copies.sync_mods, sync_keys(&[&packs[0], &packs[1], &packs[2]]));
}

#[test]
fn disabling_a_mod_covers_the_profile_and_its_sync_packs() {
    let mods = vec![
        profile_mod("Sodium", local("sodium-fabric-0.5.jar"), true),
        profile_mod("Sodium", curseforge("renamed.jar"), true),
        profile_mod("Sodium", local("sodium-fabric-0.4.jar"), false),
        profile_mod("Sodium Extra", local("sodium-extra-0.5.jar"), true),
    ];
    let ids = vec![mods[0].id, mods[1].id];
    let pack = [sync_mod("Sodium", Some("AANobbMI"), "sodium-fabric-0.5.jar", ProfileSyncModStatus::Active)];

    let copies = enabled_copies(&profile(mods), &pack, Vec::new(), "sodium").unwrap();

    assert_eq!(copies, ModCopies { mod_ids: ids, sync_mods: sync_keys(&[&pack[0]]), files: Vec::new() });
}

#[test]
fn disabling_a_mod_keeps_its_addons() {
    let mods = vec![
        profile_mod("Create", local("create-1.20.1-6.0.jar"), true),
        profile_mod("Create Confectionery", local("create-confectionery1.20.1_v1.1.jar"), true),
        profile_mod("Create Enchantment Industry", local("create_enchantment_industry-1.2.jar"), true),
    ];
    let create = mods[0].id;

    assert_eq!(enabled_copies(&profile(mods), &[], Vec::new(), "create").unwrap().mod_ids, vec![create]);
}

#[test]
fn a_mod_is_found_by_its_whole_name_in_a_title_or_file() {
    let finds = |target: &str, name: &str, file: &str| {
        enabled_copies(&profile(vec![profile_mod(name, local(file), true)]), &[], Vec::new(), target).is_some()
    };

    assert!(finds("citresewn_neopatcher", "Renamed", "citresewn_neopatcher-1.2.0-1.2.2.jar"));
    assert!(finds("citresewn_neopatcher", "CITResewnNeoPatcher 1.2.0-1.2.2-1.21.1", "renamed.jar"));
    assert!(finds("fabric-api", "Renamed", "fabric-api-0.92.2+1.20.1.jar"));
    assert!(finds("3dskinlayers", "Renamed", "3dskinlayers-fabric-1.6.2-mc1.20.1.jar"));
    assert!(finds("cloth_config", "Renamed", "cloth-config-11.1.118-fabric.jar"));
    assert!(finds("customskinloader", "Renamed", "CustomSkinLoader_Universal-15.2.jar"));

    assert!(!finds("citresewn", "CITResewnNeoPatcher 1.2.0", "citresewn_neopatcher-1.2.0-1.2.2.jar"));
    assert!(!finds("sodium", "Sodium Extra 0.5", "sodium-extra-0.5.jar"));
}

#[test]
fn disabling_tells_a_missing_mod_from_one_that_is_off() {
    let off = profile(vec![profile_mod("Sodium", local("sodium-fabric-0.5.jar"), false)]);

    assert_eq!(enabled_copies(&off, &[], Vec::new(), "sodium"), Some(ModCopies::default()));
    assert_eq!(enabled_copies(&off, &[], Vec::new(), "lithium"), None);
}

fn local_mod(file: &str, ids: &[&str]) -> LocalMod {
    LocalMod { path: file.into(), file_name: file.to_string(), ids: ids.iter().map(|id| id.to_string()).collect() }
}

#[test]
fn a_local_mod_is_found_by_its_id() {
    let mods = vec![
        local_mod("SomeClient-3.0.jar", &["some-client"]),
        local_mod("some-1.0.jar", &["some"]),
        local_mod("unreadable-1.0.jar", &[]),
        local_mod("other-1.0.jar", &["another"]),
    ];
    let files = |target: &str| local_mods_of(mods.clone(), target).into_iter().map(|m| m.file_name).collect::<Vec<_>>();

    assert_eq!(files("some_client"), ["SomeClient-3.0.jar"]);
    assert_eq!(files("some"), ["some-1.0.jar"]);
    assert_eq!(files("unreadable"), ["unreadable-1.0.jar"]);
    assert!(files("other").is_empty());
    assert!(files("").is_empty());
}

#[test]
fn disabling_a_mod_covers_local_files_too() {
    let on = profile(vec![profile_mod("Sodium", local("sodium-fabric-0.5.jar"), true)]);
    let off = profile(vec![profile_mod("Sodium", local("sodium-fabric-0.5.jar"), false)]);
    let files = || vec![local_mod("mods/sodium-0.4.jar", &["sodium"]), local_mod("mods/lithium.jar", &["lithium"])];
    let copies = |profile: &Profile, target: &str| enabled_copies(profile, &[], files(), target);
    let only_file = |file: &str| Some(ModCopies { files: vec![file.to_string()], ..Default::default() });

    let both = ModCopies { mod_ids: vec![on.mods[0].id], sync_mods: Vec::new(), files: vec!["mods/sodium-0.4.jar".to_string()] };
    assert_eq!(copies(&on, "sodium"), Some(both));
    assert_eq!(copies(&off, "sodium"), only_file("mods/sodium-0.4.jar"));
    assert_eq!(copies(&off, "lithium"), only_file("mods/lithium.jar"));
    assert_eq!(copies(&off, "iris"), None);
}

fn switched_on(name: &str, provides: &[&str], requires: &[&str]) -> SwitchedOnMod {
    let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    SwitchedOnMod {
        name: name.to_string(),
        copy: ModCopies { files: vec![name.to_string()], ..Default::default() },
        links: ModLinks { provides: ids(provides), requires: ids(requires) },
    }
}

fn disabled_with(target: &str, mods: &[SwitchedOnMod], pack: &[ModLinks]) -> Vec<String> {
    let mut copies = ModCopies { files: vec![target.to_string()], ..Default::default() };
    let names = add_dependents(&mut copies, mods, pack);
    assert_eq!(copies.files[1..], names);
    names
}

#[test]
fn disabling_a_mod_takes_along_what_needs_it() {
    let mods = [
        switched_on("Pregen", &["pregen"], &["voxy-extra"]),
        switched_on("Voxy Extra", &["voxy-extra"], &["voxy", "fabric-api"]),
        switched_on("Voxy", &["voxy"], &["sodium"]),
        switched_on("Sodium", &["sodium"], &["minecraft"]),
        switched_on("Fabric API", &["fabric-api"], &[]),
        switched_on("Broken before", &["broken"], &["never-installed"]),
    ];

    assert_eq!(disabled_with("Voxy", &mods, &[]), ["Voxy Extra", "Pregen"]);
    assert!(disabled_with("Pregen", &mods, &[]).is_empty());
}

#[test]
fn a_mod_stays_on_while_something_else_brings_what_it_needs() {
    let mods = [
        switched_on("Library", &["library"], &[]),
        switched_on("Bundle", &["bundle", "library"], &[]),
        switched_on("Sodium", &["sodium"], &[]),
        switched_on("Iris", &["iris"], &["library", "sodium"]),
    ];
    let pack = [switched_on("", &["sodium"], &[]).links];

    assert!(disabled_with("Library", &mods, &[]).is_empty());
    assert_eq!(disabled_with("Sodium", &mods, &[]), ["Iris"]);
    assert!(disabled_with("Sodium", &mods, &pack).is_empty());
}
