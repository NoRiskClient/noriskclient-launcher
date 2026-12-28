use super::live::map;
use super::{ChatAuth, ChatCard, ChatMessage, ChatSummary, LastMessage, MessagePage, MessageRemoved, OutgoingMessage, Reaction, ReplyPreview, TypingEvent};
use crate::error::{AppError, Result};
use crate::utils::api_base::api_url;
use crate::utils::http_client::{nrc_delete, nrc_get, nrc_post, nrc_put};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Participant {
    pub user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    #[serde(rename = "_id")]
    pub id: String,
    #[serde(default)]
    pub participants: Vec<Participant>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub unread_messages: Option<u32>,
    #[serde(default)]
    pub latest_message: Option<Message>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MessageReaction {
    #[serde(rename = "emojiUnicode")]
    pub emoji: String,
    pub reactor: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    #[serde(rename = "_id")]
    pub id: String,
    pub chat_id: String,
    pub sender_id: Uuid,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub relates_to: Option<String>,
    #[serde(default)]
    pub created_at: Option<i64>,
    #[serde(default)]
    pub sent_at: Option<i64>,
    #[serde(default)]
    pub timestamp: Option<i64>,
    #[serde(default)]
    pub edited_at: Option<i64>,
    #[serde(default)]
    pub deleted_at: Option<i64>,
    #[serde(default)]
    pub reactions: Vec<MessageReaction>,
    #[serde(default)]
    pub card: Option<ChatCard>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    #[serde(alias = "_id", alias = "messageId")]
    pub id: String,
    pub chat_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Typing {
    pub chat_id: String,
    pub user_uuid: Uuid,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SendBody<'a> {
    content: &'a str,
    relates_to: Option<String>,
}

fn group_reactions(reactions: Vec<MessageReaction>) -> Vec<Reaction> {
    let mut grouped: Vec<Reaction> = Vec::new();
    for reaction in reactions {
        match grouped.iter_mut().find(|r| r.emoji == reaction.emoji) {
            Some(existing) => existing.users.push(reaction.reactor),
            None => grouped.push(Reaction { emoji: reaction.emoji, users: vec![reaction.reactor] }),
        }
    }
    grouped
}

impl From<Message> for ChatMessage {
    fn from(message: Message) -> Self {
        let deleted = message.deleted_at.is_some();
        Self {
            id: message.id,
            chat_id: message.chat_id,
            sender_id: message.sender_id,
            content: if deleted { String::new() } else { message.content },
            created_at: message.created_at.or(message.sent_at).or(message.timestamp).unwrap_or(0),
            edited_at: message.edited_at,
            deleted,
            reply_to: message.relates_to.map(|id| ReplyPreview { id, sender_id: None, content: String::new(), deleted: false }),
            reactions: group_reactions(message.reactions),
            images: Vec::new(),
            card: message.card,
            nonce: None,
        }
    }
}

impl From<Chat> for ChatSummary {
    fn from(chat: Chat) -> Self {
        Self {
            id: chat.id,
            members: chat.participants.into_iter().map(|p| p.user_id).collect(),
            name: chat.name,
            unread: chat.unread_messages.unwrap_or(0),
            last_message: chat.latest_message.map(|m| LastMessage::from(&ChatMessage::from(m))),
        }
    }
}

pub fn page_cursor(page: u32) -> String {
    page.to_string()
}

pub fn cursor_page(cursor: Option<&str>) -> Result<u32> {
    match cursor {
        None => Ok(1),
        Some(value) => value
            .parse::<u32>()
            .ok()
            .filter(|page| *page >= 1)
            .ok_or_else(|| AppError::InvalidInput("Invalid chat cursor".into())),
    }
}

pub fn page(messages: Vec<Message>, page: u32) -> MessagePage {
    let next = (!messages.is_empty()).then(|| page_cursor(page + 1));
    MessagePage { messages: messages.into_iter().map(Into::into).collect(), next }
}

pub fn live_event(kind: &str, payload: Value) -> Option<Value> {
    match kind {
        "message_received" | "message_updated" => map(payload, |m: Message| ChatMessage::from(m)),
        "message_deleted" => map(payload, |r: Removed| MessageRemoved { chat_id: r.chat_id, id: r.id }),
        "user_typing" => map(payload, |t: Typing| TypingEvent { chat_id: t.chat_id, user_id: t.user_uuid, typing: true }),
        "chat_created" => map(payload, |c: Chat| ChatSummary::from(c)),
        _ => Some(payload),
    }
}

fn url(auth: &ChatAuth, path: &str) -> String {
    api_url(auth.is_experimental, &format!("messaging/{}", path))
}

fn message_url(auth: &ChatAuth, message_id: &str) -> String {
    url(auth, &format!("message/{}", urlencoding::encode(message_id)))
}

pub async fn private_chat(auth: &ChatAuth, friend: &Uuid) -> Result<ChatSummary> {
    nrc_get(url(auth, &format!("chat/private/{}", friend)))
        .bearer(&auth.token)
        .json::<Chat>("Chat get/create private")
        .await
        .map(Into::into)
}

pub async fn chats(auth: &ChatAuth) -> Result<Vec<ChatSummary>> {
    let chats = nrc_get(url(auth, "chat/private"))
        .bearer(&auth.token)
        .json::<Vec<Chat>>("Chat get private list")
        .await?;
    Ok(chats.into_iter().map(Into::into).collect())
}

pub async fn messages(auth: &ChatAuth, chat_id: &str, cursor: Option<&str>, limit: u32) -> Result<MessagePage> {
    let number = cursor_page(cursor)?;
    let messages = nrc_get(url(auth, &format!("chat/{}/messages", urlencoding::encode(chat_id))))
        .bearer(&auth.token)
        .query(&[("page", number.to_string()), ("limit", limit.to_string())])
        .json::<Vec<Message>>("Chat get messages")
        .await?;
    Ok(page(messages, number))
}

pub async fn send(auth: &ChatAuth, chat_id: &str, message: &OutgoingMessage) -> Result<ChatMessage> {
    nrc_post(url(auth, &format!("chat/{}/messages", urlencoding::encode(chat_id))))
        .bearer(&auth.token)
        .json_body(&SendBody { content: &message.content, relates_to: message.reply_to.clone() })
        .json::<Message>("Chat send message")
        .await
        .map(Into::into)
}

pub async fn edit(auth: &ChatAuth, message_id: &str, content: &str) -> Result<ChatMessage> {
    nrc_put(message_url(auth, message_id))
        .bearer(&auth.token)
        .json_body(&json!({ "content": content }))
        .json::<Message>("Chat edit message")
        .await
        .map(Into::into)
}

pub async fn delete(auth: &ChatAuth, message_id: &str) -> Result<()> {
    nrc_delete(message_url(auth, message_id))
        .bearer(&auth.token)
        .expect_success("Chat delete message")
        .await
}

pub async fn react(auth: &ChatAuth, message_id: &str, emoji: &str, add: bool) -> Result<()> {
    let url = format!("{}/reaction", message_url(auth, message_id));
    if add {
        nrc_post(url)
            .bearer(&auth.token)
            .json_body(&json!({ "emoji": emoji }))
            .expect_success("Chat add reaction")
            .await
    } else {
        nrc_delete(url)
            .bearer(&auth.token)
            .query(&[("emoji", emoji)])
            .expect_success("Chat remove reaction")
            .await
    }
}
