use noriskclient_launcher_v3_lib::friends::chat::{v2::MessageView, ChatMessage, ChatCard};
use serde_json::json;
use uuid::Uuid;

fn message(card: serde_json::Value) -> ChatMessage {
    let view: MessageView = serde_json::from_value(json!({ "id": "m1", "chatId": "c1", "senderId": Uuid::from_u128(1), "content": "", "createdAt": 1, "card": card })).unwrap();
    view.into()
}

#[test]
fn a_call_card_is_read_with_its_participants() {
    let card = message(json!({ "type": "call", "callId": "g", "startedAt": 5, "endedAt": null, "participants": [Uuid::from_u128(2)], "missed": [] })).card;
    assert_eq!(
        card,
        Some(ChatCard::Call { call_id: "g".into(), started_at: 5, ended_at: None, participants: vec![Uuid::from_u128(2)], missed: vec![] })
    );
}

#[test]
fn other_cards_do_not_break_the_message() {
    assert_eq!(message(json!({ "type": "server", "address": "norisk.gg" })).card, Some(ChatCard::Other));
}

#[test]
fn the_call_card_goes_to_the_app_in_camel_case() {
    let value = serde_json::to_value(message(json!({ "type": "call", "callId": "g", "startedAt": 5, "participants": [], "missed": [] }))).unwrap();
    assert_eq!(value["card"]["callId"], "g");
    assert_eq!(value["card"]["type"], "call");
}
