use noriskclient_launcher_v3_lib::commands::crash_fix_command::{local_mods_of, pick_conflict_target, pick_update_target, SkipReason};
use noriskclient_launcher_v3_lib::integrations::unified_mod::{ModPlatform, UnifiedVersion, UnifiedVersionFile, UnifiedVersionType};
use noriskclient_launcher_v3_lib::utils::local_mods::LocalMod;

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
