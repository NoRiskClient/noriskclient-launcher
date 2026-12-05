use noriskclient_launcher_v3_lib::minecraft::api::cape_api::{legacy_next, legacy_page, CapeBrowsePage};

#[test]
fn a_legacy_bookmark_names_the_old_route_page() {
    assert_eq!(legacy_page("page:3"), Some(3));
}

#[test]
fn a_cursor_from_the_new_route_is_not_a_legacy_page() {
    assert_eq!(legacy_page("12:5c2f0a"), None);
    assert_eq!(legacy_page("page:soon"), None);
}

#[test]
fn the_old_route_points_to_its_next_page_until_the_last_one() {
    assert_eq!(legacy_next(0, 3), Some("page:1".to_string()));
    assert_eq!(legacy_next(2, 3), None);
    assert_eq!(legacy_next(0, 0), None);
}

const CREATOR: &str = "0b4b7e3a-6c4e-4a43-9a0e-2f3c4d5e6f70";

fn page(json: serde_json::Value) -> serde_json::Value {
    let page: CapeBrowsePage = serde_json::from_value(json).unwrap();
    serde_json::to_value(page.with_creator_names()).unwrap()
}

fn cape() -> serde_json::Value {
    serde_json::json!({ "_id": "abc", "accepted": true, "uses": 3, "firstSeen": CREATOR })
}

#[test]
fn a_cape_shows_the_name_of_the_player_who_made_it() {
    let shown = page(serde_json::json!({ "capes": [cape()], "names": { CREATOR: "CapeMaker" } }));
    assert_eq!(shown["capes"][0]["creatorName"], "CapeMaker");
}

#[test]
fn a_backend_without_names_still_lists_its_capes() {
    let shown = page(serde_json::json!({ "capes": [cape()], "nextCursor": "3:abc" }));
    assert_eq!(shown["capes"][0]["_id"], "abc");
    assert!(shown["capes"][0].get("creatorName").is_none());
    assert_eq!(shown["nextCursor"], "3:abc");
}
