use noriskclient_launcher_v3_lib::utils::streaming_detect::{any_streaming_app, is_streaming_app, streaming_detected};

#[test]
fn common_streaming_apps_are_recognised() {
    for name in [
        "obs64.exe",
        "obs32.exe",
        "obs.exe",
        "obs",
        "OBS64.EXE",
        "Streamlabs OBS.exe",
        "Streamlabs Desktop.exe",
        "XSplit.Core.exe",
        "TwitchStudio.exe",
        "Meld Studio.exe",
        "PRISMLiveStudio.exe",
    ] {
        assert!(is_streaming_app(name), "{name} should count as streaming software");
    }
}

#[test]
fn ordinary_apps_and_lookalikes_are_ignored() {
    for name in ["javaw.exe", "Discord.exe", "obsidian.exe", "chrome.exe", "", "robs.exe", "obs64.exe.bak"] {
        assert!(!is_streaming_app(name), "{name} should not count as streaming software");
    }
}

#[test]
fn one_streaming_app_among_many_is_enough() {
    assert!(any_streaming_app(["explorer.exe", "javaw.exe", "obs64.exe"]));
    assert!(!any_streaming_app(["explorer.exe", "javaw.exe"]));
    assert!(!any_streaming_app(Vec::<&str>::new()));
}

#[test]
fn nothing_is_known_before_the_first_scan() {
    assert_eq!(streaming_detected(), None);
}
