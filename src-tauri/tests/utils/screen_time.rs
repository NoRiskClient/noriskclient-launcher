use noriskclient_launcher_v3_lib::utils::screen_time::*;
use std::time::Duration;

const SHOWN: Presence = Presence {
    visible: true,
    focused: false,
};
const IN_FRONT: Presence = Presence {
    visible: true,
    focused: true,
};
const AWAY: Presence = Presence {
    visible: false,
    focused: false,
};

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn tally(visible: u64, focused: u64) -> Tally {
    Tally {
        visible: secs(visible),
        focused: secs(focused),
    }
}

#[test]
fn counts_only_while_shown_and_focus_only_while_in_front() {
    let mut time = Tally::default();
    time.add(secs(1), IN_FRONT);
    time.add(secs(1), SHOWN);
    time.add(secs(1), AWAY);

    assert_eq!(time, tally(2, 1));
}

#[test]
fn a_long_gap_between_two_looks_counts_as_a_short_one() {
    let mut time = Tally::default();
    time.add(secs(8 * 3600), IN_FRONT);

    assert_eq!(time.visible, LONGEST_STEP);
}

#[test]
fn reports_whole_seconds_and_keeps_the_rest() {
    let mut time = Tally::default();
    time.add(Duration::from_millis(2600), IN_FRONT);

    let reported = time.take_whole_seconds();

    assert_eq!(reported, tally(2, 2));
    assert_eq!(time.visible, Duration::from_millis(600));
    assert_eq!(time.focused, Duration::from_millis(600));
}

#[test]
fn what_could_not_be_sent_comes_back_up_to_a_limit() {
    let mut time = tally(3, 0);

    time.put_back(tally(60, 40));
    assert_eq!(time, tally(63, 40));

    time.put_back(tally(5000, 5000));
    assert_eq!(
        time,
        Tally {
            visible: MOST_KEPT,
            focused: MOST_KEPT
        }
    );
}

#[test]
fn time_goes_to_the_tab_that_is_open_and_to_loading_before_one_is_named() {
    let mut watch = Watch::default();
    watch.add(secs(2), IN_FRONT);
    watch.tab = Some(tab_name("play"));
    watch.add(secs(3), IN_FRONT);
    watch.tab = Some(tab_name("profiles"));
    watch.add(secs(4), SHOWN);
    watch.add(secs(1), AWAY);

    let mut reported = watch.take_whole_seconds();
    reported.sort_by(|a, b| a.0.cmp(&b.0));

    assert_eq!(
        reported,
        vec![
            (LOADING_TAB.to_string(), tally(2, 2)),
            ("play".to_string(), tally(3, 3)),
            ("profiles".to_string(), tally(4, 0)),
        ]
    );
    assert!(watch.take_whole_seconds().is_empty());
}

#[test]
fn a_tab_name_is_a_short_plain_word() {
    assert_eq!(tab_name("Profiles"), "profiles");
    assert_eq!(tab_name("/mods?query=<script>"), "modsqueryscript");
    assert_eq!(tab_name("  "), UNKNOWN_TAB);
    assert_eq!(tab_name(&"a".repeat(200)).len(), LONGEST_TAB_NAME);
}

#[test]
fn no_more_tabs_are_kept_than_a_launcher_has() {
    let mut watch = Watch::default();
    for index in 0..(MOST_TABS + 10) {
        watch.tab = Some(format!("tab{index}"));
        watch.add(secs(1), SHOWN);
    }

    assert_eq!(watch.tabs.len(), MOST_TABS);
}
