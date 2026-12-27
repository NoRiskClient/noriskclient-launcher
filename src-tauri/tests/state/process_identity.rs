use chrono::{TimeZone, Utc};
use noriskclient_launcher_v3_lib::state::process_state::started_with_game;

const LAUNCH: i64 = 1_785_069_000;

fn matches(process_started_secs: u64) -> bool {
    started_with_game(Utc.timestamp_opt(LAUNCH, 0).unwrap(), process_started_secs)
}

#[test]
fn a_remembered_game_is_only_its_own_process() {
    let launch = LAUNCH as u64;
    assert!(matches(launch), "started right away");
    assert!(matches(launch + 5), "started a few seconds later");
    assert!(!matches(launch + 4 * 3600), "the pid was given to a later program");
    assert!(!matches(0), "the system hides the start time of foreign programs");
}

#[test]
fn only_files_the_launcher_does_not_manage_are_added_as_local_mods() {
    use noriskclient_launcher_v3_lib::state::process_state::{unlisted_local_mods, CrashModInfo};
    use noriskclient_launcher_v3_lib::utils::local_mods::LocalMod;
    let file = |name: &str, ids: &[&str]| LocalMod {
        path: name.into(),
        file_name: name.to_string(),
        ids: ids.iter().map(|id| id.to_string()).collect(),
    };
    let listed = [
        CrashModInfo { id: "sodium-0.8".to_string(), enabled: true, ..Default::default() },
        CrashModInfo { id: "iris".to_string(), filename: Some("Iris-1.9.jar".to_string()), enabled: true, ..Default::default() },
        CrashModInfo { id: "coolmod-1.2".to_string(), enabled: false, ..Default::default() },
    ];
    let mods = vec![
        file("sodium-0.8.jar", &["sodium"]),
        file("iris-1.9.jar", &["iris"]),
        file("coolmod-1.2.jar", &["coolmod", "coolmod_addon"]),
        file("broken.jar", &[]),
    ];

    let found = unlisted_local_mods(mods, &listed);

    let ids: Vec<_> = found.iter().map(|m| (m.id.as_str(), m.filename.as_deref(), m.enabled, m.source.as_deref())).collect();
    let expected = |id| (id, Some("coolmod-1.2.jar"), true, Some("local"));
    assert_eq!(ids, [expected("coolmod"), expected("coolmod_addon")]);
}
