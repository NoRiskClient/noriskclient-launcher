mod history;
mod offline;
mod presence;

use base64::Engine;
use noriskclient_launcher_v3_lib::feature_flags::{FeatureFlags, FlagState};
use noriskclient_launcher_v3_lib::friends::chat::media::{check_images, image_type};
use noriskclient_launcher_v3_lib::friends::chat::{live, v1, v2, ChatBackend, ChatCapabilities, ChatMessage, ChatSummary, ImageUpload};
use noriskclient_launcher_v3_lib::live::protocol::app_event;
use serde_json::{json, Value};
use uuid::Uuid;

fn me() -> Uuid {
    Uuid::from_u128(1)
}

fn friend() -> Uuid {
    Uuid::from_u128(2)
}

fn v2_message(extra: Value) -> Value {
    let mut base = json!({
        "id": "65f0a1", "chatId": "c1", "senderId": friend(), "content": "hi", "createdAt": 1000,
        "editedAt": null, "deleted": false, "replyTo": null, "reactions": [], "images": [], "card": null, "mentions": []
    });
    base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    base
}

fn from_v2(value: Value) -> ChatMessage {
    serde_json::from_value::<v2::MessageView>(value).unwrap().into()
}

fn from_v1(value: Value) -> ChatMessage {
    serde_json::from_value::<v1::Message>(value).unwrap().into()
}

fn flags(on: Option<bool>) -> FeatureFlags {
    let mut flags = FeatureFlags::default();
    if let Some(enabled) = on {
        flags.flags.insert("chat.v2".into(), FlagState { enabled, value: None });
    }
    flags
}

#[test]
fn a_v2_message_with_images_reply_and_reactions_is_normalized() {
    let message = from_v2(v2_message(json!({
        "editedAt": 2000,
        "replyTo": { "id": "65f099", "senderId": me(), "content": "earlier", "deleted": false },
        "reactions": [{ "emoji": "🔥", "users": [me(), friend()] }],
        "images": [{ "id": "i1", "url": "https://cdn/full.png", "previewUrl": "https://cdn/small.png", "width": 800, "height": 600 }]
    })));
    let value = serde_json::to_value(&message).unwrap();
    assert_eq!(value["id"], "65f0a1");
    assert_eq!(value["chatId"], "c1");
    assert_eq!(value["senderId"], friend().to_string());
    assert_eq!(value["createdAt"], 1000);
    assert_eq!(value["editedAt"], 2000);
    assert_eq!(value["deleted"], false);
    assert_eq!(value["replyTo"]["id"], "65f099");
    assert_eq!(value["replyTo"]["content"], "earlier");
    assert_eq!(value["reactions"][0]["users"].as_array().unwrap().len(), 2);
    assert_eq!(value["images"][0]["previewUrl"], "https://cdn/small.png");
    assert_eq!(value["images"][0]["width"], 800);
    assert!(value["images"][0].get("id").is_none());
}

#[test]
fn an_image_without_a_preview_shows_the_full_image() {
    let message = from_v2(v2_message(json!({
        "images": [{ "id": "i1", "url": "https://cdn/full.png", "previewUrl": null, "width": 8, "height": 6 }]
    })));
    assert_eq!(message.images[0].preview_url, "https://cdn/full.png");
}

#[test]
fn a_deleted_v2_message_has_no_text_and_no_images() {
    let message = from_v2(v2_message(json!({
        "deleted": true, "content": "",
        "images": [{ "id": "i1", "url": "u", "previewUrl": "p", "width": 1, "height": 1 }]
    })));
    assert!(message.deleted);
    assert!(message.content.is_empty());
    assert!(message.images.is_empty());
}

#[test]
fn a_v2_call_card_survives_and_unknown_cards_do_not_break_the_message() {
    let call = from_v2(v2_message(json!({ "card": { "type": "call", "callId": "g", "startedAt": 5, "participants": [], "missed": [] } })));
    assert!(call.card.is_some());
    let broken = from_v2(v2_message(json!({ "card": { "type": "call" } })));
    assert!(broken.card.is_none());
}

#[test]
fn the_v2_chat_list_is_normalized() {
    let chat: ChatSummary = serde_json::from_value::<v2::ChatView>(json!({
        "id": "c1", "type": "DIRECT", "name": null, "members": [me(), friend()], "lastActivityAt": 9,
        "lastMessage": { "id": "m9", "senderId": friend(), "content": "", "images": 2, "createdAt": 9 },
        "unread": 3, "mentions": 0, "mutedUntil": null, "readUpTo": {}, "names": {}
    }))
    .unwrap()
    .into();
    assert_eq!(chat.members, vec![me(), friend()]);
    assert_eq!(chat.unread, 3);
    let last = chat.last_message.unwrap();
    assert_eq!(last.image_count, 2);
    assert_eq!(last.created_at, 9);
    assert!(!last.deleted);
}

#[test]
fn group_chats_stay_out_of_the_v2_direct_chats() {
    let chats = ["GROUP", "DIRECT"].map(|kind| {
        serde_json::from_value::<v2::ChatView>(json!({ "id": kind, "type": kind, "members": [me(), friend()] })).unwrap()
    });
    let direct = v2::direct_chats(chats.into());
    assert_eq!(direct.iter().map(|chat| chat.id.as_str()).collect::<Vec<_>>(), ["DIRECT"]);
}

#[test]
fn a_v1_message_is_normalized_with_grouped_reactions() {
    let message = from_v1(json!({
        "_id": "m1", "chatId": "c1", "senderId": friend(), "content": "yo", "sentAt": 77, "relatesTo": "m0",
        "reactions": [{ "emojiUnicode": "👍", "reactor": me() }, { "emojiUnicode": "👍", "reactor": friend() }, { "emojiUnicode": "😂", "reactor": me() }]
    }));
    assert_eq!(message.id, "m1");
    assert_eq!(message.created_at, 77);
    assert_eq!(message.reactions.len(), 2);
    assert_eq!(message.reactions[0].users, vec![me(), friend()]);
    assert!(message.images.is_empty());
    assert!(!message.deleted);
}

#[test]
fn a_deleted_v1_message_loses_its_text() {
    let message = from_v1(json!({ "_id": "m1", "chatId": "c1", "senderId": friend(), "content": "secret", "createdAt": 5, "deletedAt": 6 }));
    assert!(message.deleted);
    assert!(message.content.is_empty());
}

#[test]
fn a_v1_chat_is_normalized() {
    let chat: ChatSummary = serde_json::from_value::<v1::Chat>(json!({
        "_id": "c1", "participants": [{ "userId": me(), "joinedAt": 1 }, { "userId": friend(), "joinedAt": 1 }],
        "unreadMessages": 4, "latestMessage": { "_id": "m1", "chatId": "c1", "senderId": friend(), "content": "x", "createdAt": 8 }
    }))
    .unwrap()
    .into();
    assert_eq!(chat.id, "c1");
    assert_eq!(chat.members, vec![me(), friend()]);
    assert_eq!(chat.unread, 4);
    assert_eq!(chat.last_message.unwrap().content, "x");
}

#[test]
fn v1_pages_travel_as_an_opaque_cursor() {
    assert_eq!(v1::cursor_page(None).unwrap(), 1);
    assert_eq!(v1::cursor_page(Some(&v1::page_cursor(3))).unwrap(), 3);
    assert!(v1::cursor_page(Some("0")).is_err());
    assert!(v1::cursor_page(Some("65f0a1")).is_err());
    let message = json!({ "_id": "m1", "chatId": "c1", "senderId": friend(), "content": "x", "createdAt": 1 });
    let page = v1::page(vec![serde_json::from_value(message).unwrap()], 2);
    assert_eq!(v1::cursor_page(page.next.as_deref()).unwrap(), 3);
    assert_eq!(v1::page(Vec::new(), 5).next, None);
}

#[test]
fn live_messages_from_both_backends_reach_the_app_in_the_same_shape() {
    let (_, new) = app_event("nrc_chat:message", v2_message(json!({}))).unwrap();
    let (_, old) = app_event("messaging:message_received", json!({ "_id": "65f0a1", "chatId": "c1", "senderId": friend(), "content": "hi", "createdAt": 1000 })).unwrap();
    assert_eq!(new, old);
    assert_eq!(new["id"], "65f0a1");
}

#[test]
fn live_deletes_and_typing_are_normalized_for_both_backends() {
    let expected = json!({ "chatId": "c1", "id": "m1" });
    assert_eq!(live::normalize("nrc_chat:message_deleted", json!({ "chatId": "c1", "id": "m1" })), Some(expected.clone()));
    assert_eq!(live::normalize("messaging:message_deleted", json!({ "chatId": "c1", "_id": "m1" })), Some(expected));
    let typing = json!({ "chatId": "c1", "userId": friend(), "typing": true });
    assert_eq!(live::normalize("nrc_chat:typing", typing.clone()), Some(typing.clone()));
    assert_eq!(live::normalize("messaging:user_typing", json!({ "chatId": "c1", "userUuid": friend(), "username": "x" })), Some(typing));
}

#[test]
fn live_chats_from_both_backends_become_summaries() {
    let (_, new) = app_event("nrc_chat:chat", json!({ "id": "c1", "members": [me()], "unread": 0, "lastMessage": null })).unwrap();
    let (_, old) = app_event("messaging:chat_created", json!({ "_id": "c1", "participants": [{ "userId": me() }] })).unwrap();
    assert_eq!(new, old);
}

#[test]
fn malformed_live_chat_messages_are_dropped() {
    assert!(app_event("nrc_chat:message", json!({ "chatId": "c1" })).is_none());
    assert!(app_event("messaging:message_received", json!({})).is_none());
}

#[test]
fn read_receipts_pass_through() {
    let read = json!({ "chatId": "c1", "userId": friend(), "at": 5 });
    assert_eq!(app_event("nrc_chat:read", read.clone()).unwrap(), ("chat:read", read));
}

#[test]
fn the_flag_picks_the_backend_and_v1_stays_the_default() {
    assert_eq!(ChatBackend::from_flags(&flags(None)), ChatBackend::V1);
    assert_eq!(ChatBackend::from_flags(&flags(Some(false))), ChatBackend::V1);
    assert_eq!(ChatBackend::from_flags(&flags(Some(true))), ChatBackend::V2);
}

#[test]
fn only_v2_offers_images_and_message_actions() {
    assert_eq!(ChatBackend::V2.capabilities(), ChatCapabilities { images: true, actions: true });
    assert_eq!(ChatBackend::V1.capabilities(), ChatCapabilities { images: false, actions: false });
}

fn upload(bytes: &[u8]) -> ImageUpload {
    ImageUpload { name: "a.png".into(), data: base64::engine::general_purpose::STANDARD.encode(bytes) }
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n0000";

#[test]
fn images_are_recognised_by_their_bytes_not_their_name() {
    assert_eq!(image_type(PNG), Some("image/png"));
    assert_eq!(image_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
    assert_eq!(image_type(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
    assert_eq!(image_type(b"\0\0\0\x18ftypmp42"), None);
}

#[test]
fn image_checks_reject_videos_oversized_files_and_too_many_images() {
    assert!(check_images(&[upload(PNG)], 100).is_ok());
    assert!(check_images(&[upload(b"\0\0\0\x18ftypmp42")], 100).is_err());
    assert!(check_images(&[upload(PNG)], 4).is_err());
    assert!(check_images(&[], 100).is_err());
    assert!(check_images(&vec![upload(PNG); 5], 100).is_err());
    assert!(check_images(&[ImageUpload { name: "x".into(), data: "%%%".into() }], 100).is_err());
}
