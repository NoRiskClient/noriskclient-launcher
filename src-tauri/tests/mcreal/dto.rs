use chrono::NaiveDate;
use noriskclient_launcher_v3_lib::minecraft::dto::mcreal::{McRealId, McRealMe, McRealPost};

const AUTHOR: &str = "26a4fcde-de39-4ff0-8ea1-786582b7d8ee";
const RATER: &str = "0f3c1a2b-9d8e-4f7a-b6c5-d4e3f2a1b0c9";

fn feed_json(post_overrides: &str, rating: &str) -> String {
    let mut post = serde_json::json!({
        "_id": "65f1c2a3b4c5d6e7f8a9b0c1", "author": AUTHOR,
        "uploadDate": "2026-11-30", "uploadTime": "18:20:00", "mcRealDate": "2026-11-30",
        "mcRealTime": "18:10:00", "region": "EUROPE", "title": "sunset", "serverIp": null,
        "friendsOnly": true, "mediaTypes": {"primary": "webp", "secondary": "webp"},
        "status": "OK", "statusInfo": null, "uploadTimestamp": 0,
        "ratings": [{"user": RATER, "isPositive": true}],
        "comments": ["65f1c2a3b4c5d6e7f8a9b0c2", "65f1c2a3b4c5d6e7f8a9b0c3"]
    });
    let overrides: serde_json::Value =
        serde_json::from_str(&format!("{{{}}}", post_overrides.trim_start_matches(','))).unwrap();
    for (key, value) in overrides.as_object().unwrap() {
        post[key] = value.clone();
    }
    let rating: serde_json::Value = serde_json::from_str(rating).unwrap();
    serde_json::json!([{ "post": post, "likes": 4, "dislikes": 1, "userRating": rating }])
        .to_string()
}

fn single_post(post_overrides: &str, rating: &str) -> McRealPost {
    McRealPost::list_from_json(&feed_json(post_overrides, rating))
        .unwrap()
        .remove(0)
}

#[test]
fn a_post_id_is_exactly_24_hex_characters() {
    assert!(McRealId::parse("65f1c2a3b4c5d6e7f8a9b0c1").is_ok());
    assert!(McRealId::parse("65f1c2a3b4c5d6e7f8a9b0c").is_err());
    assert!(McRealId::parse("65f1c2a3b4c5d6e7f8a9b0c1a").is_err());
}

#[test]
fn a_post_id_cannot_point_outside_the_cache_folder() {
    assert!(McRealId::parse("../../../../etc/passwd...").is_err());
    assert!(McRealId::parse("65f1c2a3b4c5d6e7f8a9/b0c1").is_err());
}

#[test]
fn post_ids_are_compared_case_insensitively() {
    assert_eq!(
        McRealId::parse("65F1C2A3B4C5D6E7F8A9B0C1").unwrap(),
        McRealId::parse("65f1c2a3b4c5d6e7f8a9b0c1").unwrap()
    );
}

#[test]
fn a_feed_post_does_not_reveal_who_rated_it() {
    let post = single_post("", "null");
    let shown_to_the_app = serde_json::to_string(&post).unwrap();
    assert!(!shown_to_the_app.contains(RATER));
    assert_eq!((post.likes, post.dislikes), (4, 1));
}

#[test]
fn a_feed_post_knows_my_vote_and_how_many_comments_it_has() {
    let liked = single_post(
        "",
        &format!(r#"{{"user": "{AUTHOR}", "isPositive": true}}"#),
    );
    let disliked = single_post(
        "",
        &format!(r#"{{"user": "{AUTHOR}", "isPositive": false}}"#),
    );
    let untouched = single_post("", "null");
    assert_eq!(liked.my_vote, Some(true));
    assert_eq!(disliked.my_vote, Some(false));
    assert_eq!(untouched.my_vote, None);
    assert_eq!(untouched.comment_count, 2);
}

#[test]
fn a_blank_caption_counts_as_no_caption() {
    assert_eq!(single_post("", "null").title.as_deref(), Some("sunset"));
    assert_eq!(single_post(r#","title": "   ""#, "null").title, None);
}

#[test]
fn a_post_with_a_video_slot_is_a_video_post() {
    assert!(!single_post("", "null").has_video);
    assert!(single_post(r#","mediaTypes": {"primary": "webm"}"#, "null").has_video);
}

#[test]
fn removed_and_deleted_posts_are_flagged() {
    assert!(single_post(r#","status": "REMOVED""#, "null").removed);
    assert!(single_post(r#","status": "DELETED""#, "null").deleted);
    let live = single_post("", "null");
    assert!(!live.removed && !live.deleted);
}

fn me_json(streak_days: i64, last_day: &str, punishment: &str) -> String {
    format!(
        r#"{{"user": {{"_id": "{AUTHOR}", "region": "EUROPE",
                     "streak": {{"timeZone": "Europe/Berlin", "days": {streak_days}, "lastDay": "{last_day}",
                                 "lastTimeZoneUpdate": "2000-01-01", "maxDays": 9}}}},
             "postsWithRating": {feed},
             "punishment": {punishment}}}"#,
        feed = feed_json("", "null"),
    )
}

#[test]
fn my_streak_counts_while_my_last_post_was_today_or_yesterday() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    assert_eq!(
        McRealMe::from_json(&me_json(5, "2026-11-30", "null"), today)
            .unwrap()
            .streak_days,
        5
    );
    assert_eq!(
        McRealMe::from_json(&me_json(5, "2026-11-29", "null"), today)
            .unwrap()
            .streak_days,
        5
    );
}

#[test]
fn my_streak_is_over_when_i_missed_a_day() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    assert_eq!(
        McRealMe::from_json(&me_json(5, "2026-11-28", "null"), today)
            .unwrap()
            .streak_days,
        0
    );
}

#[test]
fn my_state_lists_my_posts_of_today_and_my_region() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let me = McRealMe::from_json(&me_json(1, "2026-11-30", "null"), today).unwrap();
    assert_eq!(me.region, "EUROPE");
    assert_eq!(me.todays_posts.len(), 1);
    assert!(me.punishment.is_none());
}

#[test]
fn a_ban_from_mcreal_is_reported_with_its_reason() {
    let today = NaiveDate::from_ymd_opt(2026, 11, 30).unwrap();
    let banned = me_json(
        0,
        "2026-11-30",
        &format!(
            r#"{{"criminal": "{AUTHOR}", "timestamp": "2026-11-29T10:00:00", "duration": "P1D",
                 "moderator": "mod", "reason": "spam", "_id": "65f1c2a3b4c5d6e7f8a9b0c9"}}"#
        ),
    );
    let me = McRealMe::from_json(&banned, today).unwrap();
    assert_eq!(me.punishment.map(|p| p.reason).as_deref(), Some("spam"));
}
