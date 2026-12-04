use noriskclient_launcher_v3_lib::ads::policy::*;
use serde_json::json;
use std::time::{Duration, Instant};
use url::Url;

const PAGE: &str = "https://ads.norisk.gg/launcher.html";

fn valid() -> AdsConfig {
    builtin_config()
}

fn url(value: &str) -> Url {
    Url::parse(value).unwrap()
}

#[test]
fn each_slot_points_at_our_page_with_its_placement_and_size() {
    let config = valid();
    assert_eq!(
        config.ad_url(MAIN_AD_SLOT).unwrap().as_str(),
        "https://ads.norisk.gg/launcher.html?placement=right-rail-1&size=300x250"
    );
    assert_eq!(config.sizes().get(MAIN_AD_SLOT), Some(&AdSize { width: 300, height: 250 }));
}

#[test]
fn the_consent_view_uses_a_configured_slot() {
    let config = valid();
    assert!(config.ad_url(CONSENT_SLOT).is_some());
}

#[test]
fn unknown_slot_names_get_no_ad() {
    assert_eq!(valid().ad_url("sidebar-top"), None);
}

#[test]
fn only_confirmed_free_users_on_windows_see_ads() {
    let config = valid();
    assert!(shows_ads(Some(&config), Some(false), false, "windows"));

    assert!(!shows_ads(None, Some(false), false, "windows"));
    assert!(!shows_ads(Some(&config), Some(true), false, "windows"));
    assert!(!shows_ads(Some(&config), None, false, "windows"));
    assert!(!shows_ads(Some(&config), Some(false), false, "macos"));
    assert!(!shows_ads(Some(&config), Some(false), false, "linux"));
}

#[test]
fn only_the_ad_page_on_our_domain_can_report_ad_events() {
    let page = url("https://ads.norisk.gg/launcher.html");
    assert!(ad_page_ipc_allowed(ADS_WEBVIEW_LABEL, Some(&page)));
}

#[test]
fn a_page_that_left_our_domain_cannot_report_ad_events() {
    let elsewhere = url("https://evil.example/");
    assert!(!ad_page_ipc_allowed(ADS_WEBVIEW_LABEL, Some(&elsewhere)));
    assert!(!ad_page_ipc_allowed(ADS_WEBVIEW_LABEL, Some(&url("http://ads.norisk.gg/launcher.html"))));
    assert!(!ad_page_ipc_allowed(ADS_WEBVIEW_LABEL, None));
}

#[test]
fn launcher_windows_cannot_report_ad_events() {
    let page = url("https://ads.norisk.gg/launcher.html");
    for label in ["main", "clip_editor", "updater"] {
        assert!(!ad_page_ipc_allowed(label, Some(&page)), "{label}");
        assert!(!ad_page_ipc_allowed(label, None), "{label}");
    }
}

#[test]
fn the_ad_page_cannot_leave_our_domain() {
    assert!(navigation_allowed(&url("https://ads.norisk.gg/launcher.html?placement=a")));
    assert!(navigation_allowed(&url("about:blank")));

    assert!(!navigation_allowed(&url("https://evil.example/")));
    assert!(!navigation_allowed(&url("http://ads.norisk.gg/launcher.html")));
    for blocked in ["file:///etc/passwd", "norisk://launch", "tauri://localhost/", "data:text/html,x"] {
        assert!(!navigation_allowed(&url(blocked)), "{blocked}");
    }
}

#[test]
fn a_real_click_opens_one_web_link() {
    let now = Instant::now();
    let mut gate = ClickGate::default();
    gate.record_click(now);

    let opened = gate.admit("https://shop.example/landing?x=1", now + Duration::from_millis(200));
    assert_eq!(opened.unwrap().as_str(), "https://shop.example/landing?x=1");
    assert!(gate.admit("https://shop.example/second", now + Duration::from_millis(300)).is_err());
}

#[test]
fn a_link_without_a_click_is_never_opened() {
    let now = Instant::now();
    let mut gate = ClickGate::default();
    assert!(gate.admit("https://shop.example/", now).is_err());

    gate.record_click(now);
    assert!(gate.admit("https://shop.example/", now + CLICK_WINDOW + Duration::from_millis(1)).is_err());
}

#[test]
fn only_web_links_are_opened() {
    let now = Instant::now();
    for link in [
        "file:///C:/Windows/System32/calc.exe",
        "javascript:alert(1)",
        "norisk://launch",
        "ms-settings:privacy",
        "mailto:a@b.c",
        "relative/path",
    ] {
        let mut gate = ClickGate::default();
        gate.record_click(now);
        assert!(gate.admit(link, now).is_err(), "{link}");
    }

    let mut gate = ClickGate::default();
    gate.record_click(now);
    let too_long = format!("https://shop.example/{}", "a".repeat(MAX_AD_URL_LEN));
    assert!(gate.admit(&too_long, now).is_err());
}

#[test]
fn a_link_that_arrives_just_before_its_click_opens_once_the_click_lands() {
    let now = Instant::now();
    let mut gate = ClickGate::default();
    assert!(gate.admit("https://shop.example/landing", now).is_err());

    let opened = gate.record_click(now + Duration::from_millis(5));
    assert_eq!(opened.unwrap().as_str(), "https://shop.example/landing");
}

#[test]
fn a_waiting_link_expires_without_a_click() {
    let now = Instant::now();
    let mut gate = ClickGate::default();
    assert!(gate.admit("https://shop.example/landing", now).is_err());
    assert!(gate.record_click(now + CLICK_WINDOW + Duration::from_millis(1)).is_none());
}

#[test]
fn rapid_clicks_open_at_most_one_link_every_two_seconds() {
    let start = Instant::now();
    let mut gate = ClickGate::default();

    gate.record_click(start);
    assert!(gate.admit("https://a.example/", start).is_ok());

    let soon = start + Duration::from_millis(500);
    gate.record_click(soon);
    assert!(gate.admit("https://b.example/", soon).is_err());

    let later = start + OPEN_INTERVAL;
    gate.record_click(later);
    assert!(gate.admit("https://c.example/", later).is_ok());
}

#[test]
fn the_ad_reloads_at_most_every_thirty_seconds() {
    let now = Instant::now();
    assert_eq!(reload_delay(None, now), Duration::ZERO);
    assert_eq!(reload_delay(Some(now), now), RELOAD_INTERVAL);
    assert_eq!(
        reload_delay(Some(now), now + Duration::from_secs(10)),
        Duration::from_secs(20)
    );
    assert_eq!(reload_delay(Some(now), now + Duration::from_secs(45)), Duration::ZERO);
}

#[test]
fn the_ad_page_can_only_report_known_privacy_modes() {
    assert_eq!(ConsentMode::parse("closed"), Some(ConsentMode::Closed));
    assert_eq!(ConsentMode::parse("prompt"), Some(ConsentMode::Prompt));
    assert_eq!(ConsentMode::parse("dialog"), Some(ConsentMode::Dialog));
    assert_eq!(ConsentMode::parse("fullscreen"), None);
}

#[test]
fn the_ad_page_cannot_open_the_full_window_dialog_on_its_own() {
    assert!(!accepts_page_mode(ConsentMode::Closed, false, ConsentMode::Dialog));
    assert!(accepts_page_mode(ConsentMode::Closed, true, ConsentMode::Dialog));
    assert!(accepts_page_mode(ConsentMode::Prompt, false, ConsentMode::Dialog));
    assert!(accepts_page_mode(ConsentMode::Closed, false, ConsentMode::Prompt));
    assert!(accepts_page_mode(ConsentMode::Dialog, false, ConsentMode::Closed));
}

#[test]
fn only_the_first_privacy_answer_reloads_the_ad_page() {
    assert!(reload_after_consent(ConsentMode::Prompt, ConsentMode::Closed, false));
    assert!(reload_after_consent(ConsentMode::Dialog, ConsentMode::Closed, true));
    assert!(!reload_after_consent(ConsentMode::Dialog, ConsentMode::Closed, false));
    assert!(!reload_after_consent(ConsentMode::Closed, ConsentMode::Closed, true));
    assert!(!reload_after_consent(ConsentMode::Prompt, ConsentMode::Dialog, false));
}

#[test]
fn only_known_prompt_answers_reach_the_ad_page() {
    assert_eq!(ConsentAction::parse("accept"), Some(ConsentAction::Accept));
    assert_eq!(ConsentAction::parse("reject"), Some(ConsentAction::Reject));
    assert_eq!(ConsentAction::parse("customize"), Some(ConsentAction::Customize));
    assert_eq!(ConsentAction::parse("vendors"), None);
    assert_eq!(ConsentAction::parse("accept\"); alert(1); //"), None);
}

#[test]
fn the_privacy_dialog_gets_the_whole_window_to_size_itself() {
    let rect = consent_rect(1280.0, 800.0);
    assert_eq!((rect.x, rect.y, rect.width, rect.height), (0.0, 0.0, 1280.0, 800.0));
}

fn screen(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect { left, top, right, bottom }
}

#[test]
fn an_ad_without_windows_above_it_is_visible() {
    assert!(!is_occluded(screen(0, 0, 300, 250), &[]));
}

#[test]
fn a_window_over_the_whole_ad_hides_it() {
    assert!(is_occluded(screen(100, 100, 400, 350), &[screen(0, 0, 1920, 1080)]));
}

#[test]
fn a_window_over_a_corner_keeps_the_ad() {
    assert!(!is_occluded(screen(0, 0, 300, 250), &[screen(0, 0, 150, 125)]));
}

#[test]
fn two_windows_together_over_most_of_the_ad_hide_it() {
    let left_half = screen(0, 0, 150, 250);
    let right_part = screen(150, 0, 240, 250);
    assert!(is_occluded(screen(0, 0, 300, 250), &[left_half, right_part]));
}

#[test]
fn stacked_windows_over_the_same_spot_count_once() {
    let corner = screen(0, 0, 100, 250);
    assert!(!is_occluded(screen(0, 0, 300, 250), &[corner, corner, corner]));
}

#[test]
fn ads_count_as_personalized_only_with_both_profile_purposes() {
    assert!(personalized_ads(&[1, 2, 3, 4, 7]));
    assert!(!personalized_ads(&[1, 2, 3]));
    assert!(!personalized_ads(&[1, 2, 4]));
    assert!(!personalized_ads(&[]));
}

#[test]
fn an_oversized_purpose_list_from_the_page_is_ignored() {
    let flood: Vec<u32> = (0..10_000).collect();
    assert!(!personalized_ads(&flood));
}

#[test]
fn a_reloaded_ad_page_closes_a_privacy_dialog_it_no_longer_shows() {
    assert!(dialog_lost_on_load(ConsentMode::Dialog, false));
    assert!(!dialog_lost_on_load(ConsentMode::Dialog, true));
    assert!(!dialog_lost_on_load(ConsentMode::Prompt, false));
    assert!(!dialog_lost_on_load(ConsentMode::Closed, false));
}

fn id(slot: &str, window: &str) -> SlotId {
    SlotId { slot: slot.to_string(), window: window.to_string() }
}

#[test]
fn each_slot_is_only_accepted_from_its_own_window() {
    assert!(hosts_slot(MAIN_WINDOW, MAIN_AD_SLOT));
    assert!(hosts_slot(FRIENDS_WINDOW, FRIENDS_AD_SLOT));
    assert!(hosts_slot(LOG_WINDOW, LOG_AD_SLOT));
    assert!(hosts_slot("chat_0f3c9a1b", CHAT_AD_SLOT));
    assert!(!hosts_slot("chat_", CHAT_AD_SLOT));
    assert!(!hosts_slot(MAIN_WINDOW, FRIENDS_AD_SLOT));
    assert!(!hosts_slot(FRIENDS_WINDOW, CHAT_AD_SLOT));
    assert!(!hosts_slot("updater", LOG_AD_SLOT));
    assert!(!hosts_slot(MAIN_WINDOW, "unknown-slot"));
}

#[test]
fn only_windows_with_a_slot_can_host_the_ad() {
    for window in [MAIN_WINDOW, FRIENDS_WINDOW, LOG_WINDOW, "chat_0f3c9a1b"] {
        assert!(is_ad_host(window), "{window}");
    }
    for window in ["updater", "clip-overlay", "single_log_window_1"] {
        assert!(!is_ad_host(window), "{window}");
    }
}

#[test]
fn the_ad_follows_the_focused_window() {
    let friends = id(FRIENDS_AD_SLOT, FRIENDS_WINDOW);
    let main = id(MAIN_AD_SLOT, MAIN_WINDOW);
    let both = [&friends, &main];
    assert_eq!(pick_slot(&both, Some(FRIENDS_WINDOW), Some(&main)), Some(&friends));
    assert_eq!(pick_slot(&both, Some(MAIN_WINDOW), Some(&friends)), Some(&main));
}

#[test]
fn two_chat_windows_each_get_the_ad_when_focused() {
    let first = id(CHAT_AD_SLOT, "chat_a");
    let second = id(CHAT_AD_SLOT, "chat_b");
    let both = [&first, &second];
    assert_eq!(pick_slot(&both, Some("chat_b"), Some(&first)), Some(&second));
    assert_eq!(pick_slot(&both, Some("chat_a"), Some(&second)), Some(&first));
}

#[test]
fn without_a_focused_candidate_the_ad_stays_where_it_is() {
    let friends = id(FRIENDS_AD_SLOT, FRIENDS_WINDOW);
    let main = id(MAIN_AD_SLOT, MAIN_WINDOW);
    let both = [&friends, &main];
    assert_eq!(pick_slot(&both, None, Some(&friends)), Some(&friends));
    assert_eq!(pick_slot(&both, Some("updater"), Some(&friends)), Some(&friends));
}

#[test]
fn the_launcher_slot_comes_first_when_nothing_decides() {
    let friends = id(FRIENDS_AD_SLOT, FRIENDS_WINDOW);
    let main = id(MAIN_AD_SLOT, MAIN_WINDOW);
    assert_eq!(pick_slot(&[&friends, &main], None, None), Some(&main));
    assert_eq!(pick_slot(&[&friends], None, None), Some(&friends));
    assert_eq!(pick_slot(&[], Some(FRIENDS_WINDOW), None), None);
}

#[test]
fn a_page_stands_in_only_for_a_slot_of_the_same_size() {
    let rail = url("https://ads.norisk.gg/launcher.html?placement=right-rail-1&size=300x250");
    let friends = url("https://ads.norisk.gg/launcher.html?placement=right-rail-2&size=300x250");
    let tall = url("https://ads.norisk.gg/launcher.html?placement=right-rail-2&size=300x600");
    assert!(same_ad_size(&rail, &friends));
    assert!(!same_ad_size(&rail, &tall));
    assert!(!same_ad_size(&url(PAGE), &url(PAGE)));
}

#[test]
fn only_the_ad_webview_label_counts_as_the_ad_webview() {
    assert!(is_ad_webview(ADS_WEBVIEW_LABEL));
    for label in ["ads-frame-top", "adsettings", "main", "ad"] {
        assert!(!is_ad_webview(label), "{label}");
    }
}

#[test]
fn a_long_google_click_link_still_opens() {
    let now = Instant::now();
    let mut gate = ClickGate::default();
    gate.record_click(now);
    let link = format!("https://www.googleadservices.com/pagead/aclk?sa=L&ai={}&adurl=https://shop.example/", "x".repeat(3000));
    assert!(gate.admit(&link, now).is_ok());
}

fn switch(value: serde_json::Value) -> Option<AdsSwitch> {
    serde_json::from_value(value).ok()
}

#[test]
fn ads_run_unless_the_server_switches_them_off() {
    assert!(ads_config(None).is_some());
    assert!(ads_config(switch(json!({"enabled": true}))).is_some());
    assert!(ads_config(switch(json!({"enabled": false}))).is_none());
}

#[test]
fn an_old_server_config_without_the_switch_keeps_ads_on() {
    assert!(ads_config(switch(json!({"pageUrl": PAGE, "slots": {}}))).is_some());
}

#[test]
fn norisk_plus_players_only_see_ads_with_the_local_debug_switch() {
    let config = builtin_config();
    assert!(!shows_ads(Some(&config), Some(true), false, "windows"));
    assert!(shows_ads(Some(&config), Some(true), true, "windows"));
    assert!(!shows_ads(None, Some(true), true, "windows"));
}

#[test]
fn every_window_has_its_own_builtin_placement() {
    let config = valid();
    let placement = |slot: &str| {
        config
            .ad_url(slot)
            .and_then(|url| url.query_pairs().find(|(key, _)| key == "placement").map(|(_, value)| value.into_owned()))
    };
    assert_eq!(placement(MAIN_AD_SLOT).as_deref(), Some("right-rail-1"));
    assert_eq!(placement(FRIENDS_AD_SLOT).as_deref(), Some("right-rail-1"));
    assert_eq!(placement(LOG_AD_SLOT).as_deref(), Some("left-rail-1"));
    assert_eq!(placement(CHAT_AD_SLOT).as_deref(), Some("left-rail-2"));
    assert_eq!(config.sizes()[CHAT_AD_SLOT], AdSize { width: 300, height: 600 });
}
