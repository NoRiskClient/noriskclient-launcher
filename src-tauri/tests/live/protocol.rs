use noriskclient_launcher_v3_lib::live::protocol::{
    app_event, gateway_url, parse_frame, should_refresh_token, typing_frame, GatewayClient,
};
use serde_json::json;
use uuid::Uuid;

fn player() -> Uuid {
    Uuid::parse_str("26a4fcde-de39-4ff0-8ea1-786582b7d8ee").unwrap()
}

#[test]
fn the_live_connection_stays_off_outside_experimental_mode() {
    assert_eq!(gateway_url(false, GatewayClient::Launcher, &player()), None);
    assert_eq!(gateway_url(false, GatewayClient::Mobile, &player()), None);
}

#[test]
fn in_experimental_mode_the_launcher_connects_to_the_staging_gateway_as_a_launcher() {
    let url = gateway_url(true, GatewayClient::Launcher, &player()).unwrap();
    assert!(url.starts_with("wss://api-staging.norisk.gg/"));
    assert!(url.contains("/launcher/"));
    assert!(url.contains("uuid=26a4fcde-de39-4ff0-8ea1-786582b7d8ee"));
}

#[test]
fn the_phone_connects_as_a_phone() {
    let url = gateway_url(true, GatewayClient::Mobile, &player()).unwrap();
    assert!(url.contains("/mobile/"));
}

#[test]
fn the_token_never_travels_in_the_address() {
    let url = gateway_url(true, GatewayClient::Launcher, &player()).unwrap();
    assert!(!url.contains("token"));
}

#[test]
fn a_frame_carries_its_channel_and_json_payload() {
    let (channel, payload) = parse_frame(r#"nrc_chat:typing 42 {"chatId":"c1","userId":"u1","typing":true} "#).unwrap();
    assert_eq!(channel, "nrc_chat:typing");
    assert_eq!(payload["chatId"], "c1");
}

#[test]
fn a_broken_frame_is_ignored() {
    assert!(parse_frame("garbage").is_none());
    assert!(parse_frame("nrc_chat:typing 3 {not json").is_none());
}

#[test]
fn chat_messages_from_the_new_chat_server_reach_the_chat() {
    let (event, _) = app_event("nrc_chat:message", json!({"id": "m1", "chatId": "c1", "senderId": player(), "createdAt": 1})).unwrap();
    assert_eq!(event, "chat:message_received");
}

#[test]
fn chat_messages_from_the_old_messaging_backend_still_reach_the_chat() {
    let (event, _) = app_event("messaging:message_received", json!({"_id": "m1", "chatId": "c1", "senderId": player()})).unwrap();
    assert_eq!(event, "chat:message_received");
}

#[test]
fn friends_going_online_and_typing_and_device_changes_reach_the_app() {
    assert_eq!(app_event("nrc_friends:friend_online", json!({})).unwrap().0, "friends:friend_online");
    assert_eq!(app_event("nrc_chat:typing", json!({"chatId": "c1", "userId": player()})).unwrap().0, "chat:user_typing");
    assert_eq!(app_event("nrc_chat:clients", json!({})).unwrap().0, "friends:clients");
}

#[test]
fn unknown_channels_are_dropped() {
    assert!(app_event("nrc_cosmetics:whatever", json!({})).is_none());
}

#[test]
fn typing_is_sent_as_channel_and_plain_json_because_the_chat_server_reads_the_body_as_json() {
    assert_eq!(typing_frame("c1"), r#"nrc_chat:typing {"chatId":"c1"}"#);
}

#[test]
fn an_expired_or_invalid_token_asks_for_a_fresh_one_instead_of_retrying() {
    assert!(should_refresh_token(1008, "token_expired"));
    assert!(should_refresh_token(1008, "token_invalid"));
    assert!(!should_refresh_token(1006, ""));
    assert!(!should_refresh_token(1008, "rate_limited"));
}
