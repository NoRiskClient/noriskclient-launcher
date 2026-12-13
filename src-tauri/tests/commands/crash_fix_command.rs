use noriskclient_launcher_v3_lib::commands::crash_fix_command::pick_update_target;
use noriskclient_launcher_v3_lib::integrations::unified_mod::{ModPlatform, UnifiedVersion, UnifiedVersionType};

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
