use super::{v2, ChatAuth, ChatMessage, MessagePage, SyncedMessages};
use crate::error::Result;
use log::{debug, warn};
use sqlx::types::Json;
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

pub const MAX_MESSAGES: usize = 200;
pub const MAX_CHATS: i64 = 50;

#[derive(Debug, Clone, PartialEq)]
pub struct ChatHistory {
    pub messages: Vec<ChatMessage>,
    pub complete: bool,
    pub synced_at: i64,
}

impl ChatHistory {
    pub fn from_page(page: MessagePage, synced_at: i64) -> Self {
        Self { complete: page.next.is_none(), messages: page.messages, synced_at }
    }

    pub fn page(&self) -> MessagePage {
        let oldest = self.messages.first().filter(|_| !self.complete);
        MessagePage { next: oldest.map(|m| m.id.clone()), messages: self.messages.clone() }
    }

    pub fn apply(&mut self, changed: Vec<ChatMessage>, synced_at: i64) -> Vec<ChatMessage> {
        let oldest = self.messages.first().map(|m| m.id.clone()).unwrap_or_default();
        let (older, recent): (Vec<_>, Vec<_>) = changed.into_iter().partition(|m| !self.complete && m.id < oldest);
        for message in recent {
            match self.messages.binary_search_by(|m| m.id.cmp(&message.id)) {
                Ok(known) => self.messages[known] = message,
                Err(place) => self.messages.insert(place, message),
            }
        }
        if self.messages.len() > MAX_MESSAGES {
            self.messages.drain(..self.messages.len() - MAX_MESSAGES);
            self.complete = false;
        }
        self.synced_at = synced_at;
        older
    }
}

pub async fn load(pool: &SqlitePool, auth: &ChatAuth, chat_id: &str) -> Result<Option<ChatHistory>> {
    let row = sqlx::query("SELECT messages, complete, synced_at FROM chat_history WHERE account = ?1 AND experimental = ?2 AND chat_id = ?3")
        .bind(auth.account.to_string())
        .bind(auth.is_experimental)
        .bind(chat_id)
        .fetch_optional(pool)
        .await?;
    row.map(|row| {
        Ok(ChatHistory {
            messages: row.try_get::<Json<Vec<ChatMessage>>, _>("messages")?.0,
            complete: row.try_get("complete")?,
            synced_at: row.try_get("synced_at")?,
        })
    })
    .transpose()
}

pub async fn save(pool: &SqlitePool, auth: &ChatAuth, chat_id: &str, history: &ChatHistory) -> Result<()> {
    sqlx::query(
        "INSERT INTO chat_history (account, experimental, chat_id, messages, complete, synced_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (account, experimental, chat_id) DO UPDATE SET messages = excluded.messages,
         complete = excluded.complete, synced_at = excluded.synced_at",
    )
    .bind(auth.account.to_string())
    .bind(auth.is_experimental)
    .bind(chat_id)
    .bind(Json(&history.messages))
    .bind(history.complete)
    .bind(history.synced_at)
    .execute(pool)
    .await?;
    sqlx::query(
        "DELETE FROM chat_history WHERE account = ?1 AND experimental = ?2 AND chat_id NOT IN
         (SELECT chat_id FROM chat_history WHERE account = ?1 AND experimental = ?2 ORDER BY synced_at DESC LIMIT ?3)",
    )
    .bind(auth.account.to_string())
    .bind(auth.is_experimental)
    .bind(MAX_CHATS)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn forget_chat(pool: &SqlitePool, auth: &ChatAuth, chat_id: &str) -> Result<()> {
    sqlx::query("DELETE FROM chat_history WHERE account = ?1 AND experimental = ?2 AND chat_id = ?3")
        .bind(auth.account.to_string())
        .bind(auth.is_experimental)
        .bind(chat_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn forget_account(pool: &SqlitePool, account: &Uuid) -> Result<()> {
    sqlx::query("DELETE FROM chat_history WHERE account = ?1").bind(account.to_string()).execute(pool).await?;
    Ok(())
}

async fn remember(pool: &SqlitePool, auth: &ChatAuth, chat_id: &str, history: &ChatHistory) {
    if let Err(e) = save(pool, auth, chat_id, history).await {
        warn!("[Chat] The history was not stored: {}", e);
    }
}

pub async fn sync(pool: &SqlitePool, auth: &ChatAuth, chat_id: &str, limit: u32) -> Result<SyncedMessages> {
    let known = load(pool, auth, chat_id).await.unwrap_or_else(|e| {
        warn!("[Chat] The stored history is not readable: {}", e);
        None
    });
    let had_history = known.is_some();
    if let Some(mut history) = known {
        match v2::changes(auth, chat_id, history.synced_at).await? {
            Some((changed, synced_at)) => {
                let older = history.apply(changed, synced_at);
                remember(pool, auth, chat_id, &history).await;
                return Ok(SyncedMessages { page: history.page(), older, reset: false });
            }
            None => {
                debug!("[Chat] The stored history of {} starts over", chat_id);
                forget_chat(pool, auth, chat_id).await?;
            }
        }
    }
    let (page, synced_at) = v2::first_page(auth, chat_id, limit).await?;
    if let Some(synced_at) = synced_at {
        remember(pool, auth, chat_id, &ChatHistory::from_page(page.clone(), synced_at)).await;
    }
    Ok(SyncedMessages { page, older: Vec::new(), reset: had_history })
}
