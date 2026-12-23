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
