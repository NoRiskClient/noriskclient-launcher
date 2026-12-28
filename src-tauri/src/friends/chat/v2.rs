use super::live::map;
use super::{ChatAuth, ChatCard, ChatImage, ChatMessage, ChatSummary, LastMessage, MessagePage, MessageRemoved, OutgoingMessage, Reaction, ReplyPreview, TypingEvent};
use crate::error::Result;
use crate::utils::api_base::api_url;
use crate::utils::api_utils::parse_response_with_logging;
use crate::utils::http_client::{nrc_delete, nrc_get, nrc_patch, nrc_post, nrc_put};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

const GROUP: &str = "GROUP";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplyView {
    pub id: String,
    #[serde(default)]
    pub sender_id: Option<Uuid>,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReactionView {
    pub emoji: String,
    #[serde(default)]
    pub users: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageView {
    pub url: String,
    pub preview_url: Option<String>,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageView {
    pub id: String,
    pub chat_id: String,
    pub sender_id: Uuid,
    #[serde(default)]
    pub content: String,
    pub created_at: i64,
    #[serde(default)]
    pub edited_at: Option<i64>,
    #[serde(default)]
    pub deleted: bool,
    #[serde(default)]
    pub reply_to: Option<ReplyView>,
    #[serde(default)]
    pub reactions: Vec<ReactionView>,
    #[serde(default)]
    pub images: Vec<ImageView>,
    #[serde(default)]
    pub card: Option<Value>,
    #[serde(default)]
    pub nonce: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastMessageView {
    pub sender_id: Uuid,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub images: u32,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatView {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub members: Vec<Uuid>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub unread: u32,
    #[serde(default)]
    pub last_message: Option<LastMessageView>,
}

#[derive(Deserialize)]
struct ChatList {
    chats: Vec<ChatView>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MessageList {
    messages: Vec<MessageView>,
    #[serde(default)]
    next: Option<String>,
    #[serde(default)]
    synced_at: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Changes {
    pub reset: bool,
    pub messages: Vec<MessageView>,
    pub synced_at: i64,
}

impl Changes {
    pub fn since_last_time(self) -> Option<(Vec<ChatMessage>, i64)> {
        (!self.reset).then(|| (self.messages.into_iter().map(Into::into).collect(), self.synced_at))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Removed {
    pub chat_id: String,
    pub id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Typing {
    pub chat_id: String,
    pub user_id: Uuid,
    #[serde(default = "yes")]
    pub typing: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SendBody<'a> {
    #[serde(flatten)]
    message: &'a OutgoingMessage,
    images: Vec<String>,
}

impl From<MessageView> for ChatMessage {
    fn from(message: MessageView) -> Self {
        Self {
            id: message.id,
            chat_id: message.chat_id,
            sender_id: message.sender_id,
            content: if message.deleted { String::new() } else { message.content },
            created_at: message.created_at,
            edited_at: message.edited_at,
            deleted: message.deleted,
            reply_to: message.reply_to.map(|reply| ReplyPreview {
                id: reply.id,
                sender_id: reply.sender_id,
                content: reply.content,
                deleted: reply.deleted,
            }),
            reactions: message.reactions.into_iter().map(|r| Reaction { emoji: r.emoji, users: r.users }).collect(),
            images: if message.deleted { Vec::new() } else { message.images.into_iter().map(ChatImage::from).collect() },
            card: message.card.and_then(|card| serde_json::from_value::<ChatCard>(card).ok()),
            nonce: message.nonce,
        }
    }
}

impl From<ImageView> for ChatImage {
    fn from(image: ImageView) -> Self {
        let preview_url = image.preview_url.unwrap_or_else(|| image.url.clone());
        Self { url: image.url, preview_url, width: image.width, height: image.height }
    }
}

impl From<ChatView> for ChatSummary {
    fn from(chat: ChatView) -> Self {
        Self {
            id: chat.id,
            members: chat.members,
            name: chat.name,
            unread: chat.unread,
            last_message: chat.last_message.map(|last| LastMessage {
                sender_id: last.sender_id,
                content: last.content,
                created_at: last.created_at,
                deleted: false,
                image_count: last.images,
                card: None,
            }),
        }
    }
}

pub fn direct_chats(chats: Vec<ChatView>) -> Vec<ChatSummary> {
    chats.into_iter().filter(|chat| chat.kind != GROUP).map(Into::into).collect()
}

pub fn live_event(kind: &str, payload: Value) -> Option<Value> {
    match kind {
        "message" | "message_updated" => map(payload, |m: MessageView| ChatMessage::from(m)),
        "message_deleted" => map(payload, |r: Removed| MessageRemoved { chat_id: r.chat_id, id: r.id }),
        "typing" => map(payload, |t: Typing| TypingEvent { chat_id: t.chat_id, user_id: t.user_id, typing: t.typing }),
        "chat" => map(payload, |c: ChatView| ChatSummary::from(c)),
        _ => Some(payload),
    }
}

fn url(auth: &ChatAuth, path: &str) -> String {
    api_url(auth.is_experimental, &format!("chat/{}", path))
}

fn chat_url(auth: &ChatAuth, chat_id: &str, rest: &str) -> String {
    url(auth, &format!("chats/{}/{}", urlencoding::encode(chat_id), rest))
}

fn message_url(auth: &ChatAuth, message_id: &str) -> String {
    url(auth, &format!("messages/{}", urlencoding::encode(message_id)))
}

pub async fn private_chat(auth: &ChatAuth, friend: &Uuid) -> Result<ChatSummary> {
    nrc_post(url(auth, "chats/private"))
        .bearer(&auth.token)
        .json_body(&json!({ "friend": friend }))
        .json::<ChatView>("Chat v2 private chat")
        .await
        .map(Into::into)
}

pub async fn chats(auth: &ChatAuth) -> Result<Vec<ChatSummary>> {
    let list = nrc_get(url(auth, "chats"))
        .bearer(&auth.token)
        .json::<ChatList>("Chat v2 chats")
        .await?;
    Ok(direct_chats(list.chats))
}

async fn page(auth: &ChatAuth, chat_id: &str, cursor: Option<&str>, limit: u32) -> Result<(MessagePage, Option<i64>)> {
    let mut query = vec![("limit", limit.clamp(1, 100).to_string())];
    if let Some(before) = cursor {
        query.push(("before", before.to_string()));
    }
    let list = nrc_get(chat_url(auth, chat_id, "messages"))
        .bearer(&auth.token)
        .query(&query)
        .json::<MessageList>("Chat v2 messages")
        .await?;
    let page = MessagePage { messages: list.messages.into_iter().map(Into::into).collect(), next: list.next };
    Ok((page, list.synced_at))
}

pub async fn messages(auth: &ChatAuth, chat_id: &str, cursor: Option<&str>, limit: u32) -> Result<MessagePage> {
    page(auth, chat_id, cursor, limit).await.map(|(page, _)| page)
}

pub async fn first_page(auth: &ChatAuth, chat_id: &str, limit: u32) -> Result<(MessagePage, Option<i64>)> {
    page(auth, chat_id, None, limit).await
}

pub async fn changes(auth: &ChatAuth, chat_id: &str, since: i64) -> Result<Option<(Vec<ChatMessage>, i64)>> {
    let context = "Chat v2 changes";
    let response = nrc_get(chat_url(auth, chat_id, "changes"))
        .bearer(&auth.token)
        .query(&[("since", since.to_string())])
        .send(context)
        .await?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    parse_response_with_logging::<Changes>(response, context).await.map(Changes::since_last_time)
}

pub async fn send(auth: &ChatAuth, chat_id: &str, message: &OutgoingMessage, images: Vec<String>) -> Result<ChatMessage> {
    nrc_post(chat_url(auth, chat_id, "messages"))
        .bearer(&auth.token)
        .json_body(&SendBody { message, images })
        .json::<MessageView>("Chat v2 send")
        .await
        .map(Into::into)
}

pub async fn mark_read(auth: &ChatAuth, chat_id: &str, message_id: Option<&str>) -> Result<()> {
    nrc_post(chat_url(auth, chat_id, "read"))
        .bearer(&auth.token)
        .json_body(&message_id.map_or_else(|| json!({}), |id| json!({ "messageId": id })))
        .expect_success("Chat v2 read")
        .await
}

pub async fn edit(auth: &ChatAuth, message_id: &str, content: &str) -> Result<ChatMessage> {
    nrc_patch(message_url(auth, message_id))
        .bearer(&auth.token)
        .json_body(&json!({ "content": content }))
        .json::<MessageView>("Chat v2 edit")
        .await
        .map(Into::into)
}

pub async fn delete(auth: &ChatAuth, message_id: &str) -> Result<()> {
    nrc_delete(message_url(auth, message_id))
        .bearer(&auth.token)
        .expect_success("Chat v2 delete")
        .await
}

pub async fn react(auth: &ChatAuth, message_id: &str, emoji: &str, add: bool) -> Result<()> {
    let url = format!("{}/reactions/{}", message_url(auth, message_id), urlencoding::encode(emoji));
    let request = if add { nrc_put(url) } else { nrc_delete(url) };
    request.bearer(&auth.token).expect_success("Chat v2 reaction").await
}
