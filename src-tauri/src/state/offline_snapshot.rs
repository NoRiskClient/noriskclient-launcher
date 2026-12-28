use crate::error::Result;
use log::warn;
use serde::de::DeserializeOwned;
use serde::Serialize;
use sqlx::types::Json;
use sqlx::SqlitePool;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    User,
    Friends,
    Chats,
    Flags,
}

impl Part {
    fn key(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Friends => "friends",
            Self::Chats => "chats",
            Self::Flags => "flags",
        }
    }
}

pub struct OfflineSnapshot<'a> {
    pub pool: &'a SqlitePool,
    pub account: Uuid,
    pub is_experimental: bool,
}

impl OfflineSnapshot<'_> {
    pub async fn save<T: Serialize + Sync>(&self, part: Part, value: &T) -> Result<()> {
        sqlx::query(
            "INSERT INTO offline_snapshot (account, experimental, part, data) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (account, experimental, part) DO UPDATE SET data = excluded.data WHERE data <> excluded.data",
        )
        .bind(self.account.to_string())
        .bind(self.is_experimental)
        .bind(part.key())
        .bind(Json(value))
        .execute(self.pool)
        .await?;
        Ok(())
    }

    pub async fn remember<T: Serialize + Sync>(&self, part: Part, value: &T) {
        if let Err(e) = self.save(part, value).await {
            warn!("[Offline] {:?} was not stored: {}", part, e);
        }
    }

    pub async fn load<T: DeserializeOwned>(&self, part: Part) -> Option<T> {
        let stored: Option<String> =
            sqlx::query_scalar("SELECT data FROM offline_snapshot WHERE account = ?1 AND experimental = ?2 AND part = ?3")
                .bind(self.account.to_string())
                .bind(self.is_experimental)
                .bind(part.key())
                .fetch_optional(self.pool)
                .await
                .inspect_err(|e| warn!("[Offline] {:?} is not readable: {}", part, e))
                .ok()?;
        serde_json::from_str(&stored?)
            .inspect_err(|e| warn!("[Offline] {:?} is not usable any more: {}", part, e))
            .ok()
    }
}

pub async fn forget_account(pool: &SqlitePool, account: &Uuid) -> Result<()> {
    sqlx::query("DELETE FROM offline_snapshot WHERE account = ?1").bind(account.to_string()).execute(pool).await?;
    Ok(())
}
