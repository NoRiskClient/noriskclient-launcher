use chrono::NaiveDate;
use noriskclient_launcher_v3_lib::minecraft::dto::mcreal::McRealProfile;

const AUTHOR: &str = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()
}

fn post(id: &str, status: &str) -> serde_json::Value {
    serde_json::json!({
        "post": {
            "_id": id, "author": AUTHOR,
            "uploadDate": "2026-11-30", "uploadTime": "18:20:00", "mcRealDate": "2026-11-30",
            "mcRealTime": "18:10:00", "region": "EUROPE", "title": "sunset", "serverIp": null,
            "friendsOnly": false, "mediaTypes": {"primary": "webp", "secondary": "webp"},
            "status": status, "statusInfo": null, "uploadTimestamp": 0,
            "ratings": [], "comments": []
        },
        "likes": 2, "dislikes": 0, "userRating": null
    })
}

fn profile(overrides: serde_json::Value) -> serde_json::Value {
    let mut profile = serde_json::json!({
        "nrcUser": {"uuid": AUTHOR, "ign": "Steve"},
        "pinnedPosts": [post("65f1c2a3b4c5d6e7f8a9b0c1", "OK"), null, post("65f1c2a3b4c5d6e7f8a9b0c2", "OK")],
        "lastPosts": [post("65f1c2a3b4c5d6e7f8a9b0c3", "OK"), null, post("65f1c2a3b4c5d6e7f8a9b0c4", "DELETED"), post("65f1c2a3b4c5d6e7f8a9b0c5", "REMOVED")],
        "firstJoinTimeStamp": 1700000000000_i64,
        "lastJoinTimeStamp": 1764500000000_i64,
        "playTime": 7200000,
        "loginStreak": {"days": 12, "lastDay": "2026-12-01"},
        "mcRealStreak": {"days": 4, "lastDay": "2026-11-30"}
    });
    for (key, value) in overrides.as_object().unwrap() {
        profile[key] = value.clone();
    }
    profile
}

fn parse(overrides: serde_json::Value) -> McRealProfile {
    McRealProfile::from_json(&profile(overrides).to_string(), today()).unwrap()
}

#[test]
fn pinned_slots_keep_their_order_including_empty_ones() {
    let ids: Vec<Option<String>> = parse(serde_json::json!({}))
        .pinned
        .iter()
        .map(|slot| slot.as_ref().map(|post| post.id.clone()))
        .collect();
    assert_eq!(
        ids,
        vec![Some("65f1c2a3b4c5d6e7f8a9b0c1".to_string()), None, Some("65f1c2a3b4c5d6e7f8a9b0c2".to_string())]
    );
}

#[test]
fn recent_posts_skip_empty_removed_and_deleted_posts() {
    let ids: Vec<String> = parse(serde_json::json!({})).recent.into_iter().map(|post| post.id).collect();
    assert_eq!(ids, vec!["65f1c2a3b4c5d6e7f8a9b0c3".to_string()]);
}

#[test]
fn member_since_is_the_first_join() {
    assert_eq!(parse(serde_json::json!({})).member_since, Some(1700000000000));
}

#[test]
fn a_player_who_never_joined_has_no_member_since() {
    assert_eq!(parse(serde_json::json!({"firstJoinTimeStamp": 0})).member_since, None);
    let mut raw = profile(serde_json::json!({}));
    raw.as_object_mut().unwrap().remove("firstJoinTimeStamp");
    assert_eq!(McRealProfile::from_json(&raw.to_string(), today()).unwrap().member_since, None);
}

#[test]
fn play_time_is_passed_on_in_milliseconds() {
    assert_eq!(parse(serde_json::json!({})).play_time_ms, 7200000);
}

#[test]
fn streaks_count_when_they_continued_today_or_yesterday() {
    let profile = parse(serde_json::json!({}));
    assert_eq!(profile.login_streak_days, 12);
    assert_eq!(profile.mcreal_streak_days, 4);
}

#[test]
fn a_streak_with_a_missed_day_is_over() {
    let profile = parse(serde_json::json!({"loginStreak": {"days": 30, "lastDay": "2026-11-20"}}));
    assert_eq!(profile.login_streak_days, 0);
}

#[test]
fn the_profile_is_sent_to_the_app_in_camel_case() {
    let json = serde_json::to_value(parse(serde_json::json!({}))).unwrap();
    for key in ["pinned", "recent", "memberSince", "playTimeMs", "loginStreakDays", "mcrealStreakDays"] {
        assert!(json.get(key).is_some(), "missing {key}");
    }
    assert!(json["pinned"][1].is_null());
}
