use noriskclient_launcher_v3_lib::friends::models::{
    ApiFriendsFriendUser, ApiFriendsUser, FriendsFriendUser, FriendsPresence, FriendsUser, OnlineState,
};
use serde_json::json;
use uuid::Uuid;

pub fn friend(id: u128) -> FriendsFriendUser {
    let uuid = Uuid::from_u128(id);
    let api: ApiFriendsFriendUser = serde_json::from_value(json!({
        "noriskUser": { "uuid": uuid, "ign": "Dev" }, "otherUser": { "uuid": uuid }, "onlineState": "OFFLINE", "server": null
    }))
    .unwrap();
    api.into()
}

fn own_state(state: &str, last_active: &str, launcher_is_live: bool) -> OnlineState {
    let api: ApiFriendsUser = serde_json::from_value(json!({
        "_id": Uuid::from_u128(1), "state": state, "lastActiveState": last_active, "server": null
    }))
    .unwrap();
    FriendsUser::from_api(api, "Mira".into(), launcher_is_live).state
}

#[test]
fn friends_learn_which_apps_are_open_from_the_presence() {
    let presence: FriendsPresence = serde_json::from_value(json!({
        "friends": [{ "userId": Uuid::from_u128(2), "state": "OFFLINE", "server": null, "activity": null, "clients": ["launcher"] }]
    }))
    .unwrap();
    let mut friends = [friend(2), friend(3)];
    presence.add_to(&mut friends);
    assert_eq!(friends[0].clients, ["launcher"]);
    assert!(friends[1].clients.is_empty());
}

#[test]
fn a_backend_without_open_apps_leaves_friends_as_they_are() {
    let presence: FriendsPresence = serde_json::from_value(json!({ "friends": [{ "userId": Uuid::from_u128(2) }] })).unwrap();
    let mut friends = [friend(2)];
    presence.add_to(&mut friends);
    assert!(friends[0].clients.is_empty());
}

#[test]
fn i_am_online_while_my_launcher_is_connected() {
    assert_eq!(own_state("OFFLINE", "ONLINE", true), OnlineState::Online);
    assert_eq!(own_state("OFFLINE", "ONLINE", false), OnlineState::Offline);
    assert_eq!(own_state("BUSY", "ONLINE", true), OnlineState::Busy);
}

#[test]
fn i_stay_invisible_after_the_game_is_closed() {
    assert_eq!(own_state("OFFLINE", "INVISIBLE", true), OnlineState::Invisible);
}
