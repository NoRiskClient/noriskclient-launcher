use noriskclient_launcher_v3_lib::friends::chat::history::{self, ChatHistory, MAX_CHATS, MAX_MESSAGES};
use noriskclient_launcher_v3_lib::friends::chat::{v2, ChatAuth, ChatMessage, MessagePage};
use noriskclient_launcher_v3_lib::state::db;
use serde_json::json;
use uuid::Uuid;

fn message(number: usize, content: &str) -> ChatMessage {
    super::from_v2(super::v2_message(json!({ "id": id(number), "content": content, "createdAt": number,
        "card": { "type": "call", "callId": "k", "startedAt": 1, "endedAt": null } })))
}

fn id(number: usize) -> String {
    format!("{number:024x}")
}

fn history(numbers: std::ops::Range<usize>, next: Option<String>) -> ChatHistory {
    let messages = numbers.map(|n| message(n, "text")).collect();
    ChatHistory::from_page(MessagePage { messages, next }, 100)
}

fn auth(account: u128, is_experimental: bool) -> ChatAuth {
    ChatAuth { token: String::new(), account: Uuid::from_u128(account), is_experimental }
}

fn ids(messages: &[ChatMessage]) -> Vec<String> {
    messages.iter().map(|m| m.id.clone()).collect()
}

#[test]
fn changes_replace_known_messages_and_add_new_ones_in_order() {
    let mut history = history(5..8, Some(id(5)));
    let older = history.apply(vec![message(9, "new"), message(6, "edited"), message(8, "new")], 200);
    assert!(older.is_empty());
    assert_eq!(ids(&history.messages), [5, 6, 7, 8, 9].map(id));
    assert_eq!(history.messages[1].content, "edited");
    assert_eq!((history.synced_at, history.page().next), (200, Some(id(5))));
}

#[test]
fn a_change_before_the_stored_part_is_handed_on_and_leaves_no_gap() {
    let mut partial = history(5..8, Some(id(5)));
    let older = partial.apply(vec![message(2, "edited")], 200);
    assert_eq!((ids(&older), ids(&partial.messages)), (vec![id(2)], [5, 6, 7].map(id).to_vec()));

    let mut empty_chat = history(0..0, None);
    assert!(empty_chat.apply(vec![message(1, "first")], 200).is_empty());
    assert_eq!((ids(&empty_chat.messages), empty_chat.page().next), (vec![id(1)], None));
}

#[test]
fn a_long_chat_keeps_only_its_newest_messages_and_knows_there_are_older_ones() {
    let mut history = history(0..MAX_MESSAGES, None);
    history.apply(vec![message(MAX_MESSAGES, "new")], 200);
    assert_eq!(history.messages.len(), MAX_MESSAGES);
    assert_eq!(history.page().next, Some(id(1)));
}

#[tokio::test]
async fn a_history_belongs_to_one_account_and_server_and_goes_with_the_account() {
    let pool = db::open_in_memory().await.unwrap();
    let mine = history(1..4, Some(id(1)));
    for owner in [auth(1, true), auth(1, false), auth(2, true)] {
        history::save(&pool, &owner, "c1", &mine).await.unwrap();
    }
    assert_eq!(history::load(&pool, &auth(1, true), "c1").await.unwrap(), Some(mine.clone()));
    assert_eq!(history::load(&pool, &auth(2, false), "c1").await.unwrap(), None);

    history::forget_chat(&pool, &auth(1, true), "c1").await.unwrap();
    assert_eq!(history::load(&pool, &auth(1, true), "c1").await.unwrap(), None);
    history::forget_account(&pool, &Uuid::from_u128(1)).await.unwrap();
    assert_eq!(history::load(&pool, &auth(1, false), "c1").await.unwrap(), None);
    assert_eq!(history::load(&pool, &auth(2, true), "c1").await.unwrap(), Some(mine));
}

#[tokio::test]
async fn only_the_chats_opened_last_are_kept() {
    let pool = db::open_in_memory().await.unwrap();
    for number in 0..=MAX_CHATS {
        let mut stored = history(1..2, None);
        stored.synced_at = number;
        history::save(&pool, &auth(1, true), &format!("c{number}"), &stored).await.unwrap();
    }
    assert!(history::load(&pool, &auth(1, true), "c0").await.unwrap().is_none());
    assert!(history::load(&pool, &auth(1, true), "c1").await.unwrap().is_some());
}

#[test]
fn a_reset_carries_no_changes() {
    let changes = |reset: bool| {
        serde_json::from_value::<v2::Changes>(json!({ "reset": reset, "syncedAt": 7, "messages": [super::v2_message(json!({}))] })).unwrap()
    };
    assert!(changes(true).since_last_time().is_none());
    let (messages, synced_at) = changes(false).since_last_time().unwrap();
    assert_eq!((messages.len(), synced_at), (1, 7));
}
