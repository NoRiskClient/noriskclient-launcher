pub mod history;
pub mod live;
pub mod media;
pub mod model;
pub mod v1;
pub mod v2;

pub use model::*;

use crate::error::{AppError, Result};
use crate::feature_flags::{self, FeatureFlags};
use crate::state::db::launcher_pool;
use uuid::Uuid;

pub const V2_FLAG: &str = "chat.v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatBackend {
    V1,
    V2,
}

impl ChatBackend {
    pub fn from_flags(flags: &FeatureFlags) -> Self {
        if flags.is_on_or(V2_FLAG, false) {
            Self::V2
        } else {
            Self::V1
        }
    }

    pub fn current() -> Self {
        Self::from_flags(&feature_flags::snapshot())
    }

    pub fn capabilities(self) -> ChatCapabilities {
        let v2 = self == Self::V2;
        ChatCapabilities { images: v2, actions: v2 }
    }

    pub async fn private_chat(self, auth: &ChatAuth, friend: &Uuid) -> Result<ChatSummary> {
        match self {
            Self::V1 => v1::private_chat(auth, friend).await,
            Self::V2 => v2::private_chat(auth, friend).await,
        }
    }

    pub async fn chats(self, auth: &ChatAuth) -> Result<Vec<ChatSummary>> {
        match self {
            Self::V1 => v1::chats(auth).await,
            Self::V2 => v2::chats(auth).await,
        }
    }

    pub async fn messages(self, auth: &ChatAuth, chat_id: &str, cursor: Option<&str>, limit: u32) -> Result<MessagePage> {
        match self {
            Self::V1 => v1::messages(auth, chat_id, cursor, limit).await,
            Self::V2 => v2::messages(auth, chat_id, cursor, limit).await,
        }
    }

    pub async fn stored(self, auth: &ChatAuth, chat_id: &str) -> Result<Option<MessagePage>> {
        match self {
            Self::V1 => Ok(None),
            Self::V2 => {
                let history = history::load(&launcher_pool().await?, auth, chat_id).await?;
                Ok(history.map(|history| history.page()))
            }
        }
    }

    pub async fn sync(self, auth: &ChatAuth, chat_id: &str, limit: u32) -> Result<SyncedMessages> {
        match self {
            Self::V1 => {
                let page = v1::messages(auth, chat_id, None, limit).await?;
                Ok(SyncedMessages { page, older: Vec::new(), reset: false })
            }
            Self::V2 => history::sync(&launcher_pool().await?, auth, chat_id, limit).await,
        }
    }

    pub async fn send(self, auth: &ChatAuth, chat_id: &str, content: &str, reply_to: Option<String>) -> Result<ChatMessage> {
        match self {
            Self::V1 => v1::send(auth, chat_id, content, reply_to).await,
            Self::V2 => v2::send(auth, chat_id, content, reply_to, Vec::new()).await,
        }
    }

    pub async fn send_images(self, auth: &ChatAuth, chat_id: &str, content: &str, reply_to: Option<String>, images: &[ImageUpload]) -> Result<ChatMessage> {
        match self {
            Self::V1 => Err(AppError::InvalidOperation("Images are not supported by this chat".into())),
            Self::V2 => {
                let ids = media::upload_images(auth, images).await?;
                v2::send(auth, chat_id, content, reply_to, ids).await
            }
        }
    }

    pub async fn edit(self, auth: &ChatAuth, message_id: &str, content: &str) -> Result<ChatMessage> {
        match self {
            Self::V1 => v1::edit(auth, message_id, content).await,
            Self::V2 => v2::edit(auth, message_id, content).await,
        }
    }

    pub async fn delete(self, auth: &ChatAuth, message_id: &str) -> Result<()> {
        match self {
            Self::V1 => v1::delete(auth, message_id).await,
            Self::V2 => v2::delete(auth, message_id).await,
        }
    }

    pub async fn react(self, auth: &ChatAuth, message_id: &str, emoji: &str, add: bool) -> Result<()> {
        match self {
            Self::V1 => v1::react(auth, message_id, emoji, add).await,
            Self::V2 => v2::react(auth, message_id, emoji, add).await,
        }
    }

    pub async fn mark_read(self, auth: &ChatAuth, chat_id: &str, message_id: Option<&str>) -> Result<()> {
        match self {
            Self::V1 => Ok(()),
            Self::V2 => v2::mark_read(auth, chat_id, message_id).await,
        }
    }
}
