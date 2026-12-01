use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AdsChoice {
    On,
    Off,
}

impl AdsChoice {
    fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "on" => Some(Self::On),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdsChoiceRecord {
    pub choice: AdsChoice,
    pub decided_at: i64,
    pub declines: i64,
    pub next_ask_at: Option<i64>,
    pub reminder_views: i64,
    pub last_view_at: Option<i64>,
}

pub async fn load(pool: &SqlitePool) -> Result<Option<AdsChoiceRecord>> {
    let row = sqlx::query(
        "SELECT choice, decided_at, declines, next_ask_at, reminder_views, last_view_at FROM ads_choice WHERE id = 1",
    )
    .fetch_optional(pool)
    .await
    .map_err(AppError::from)?;
    Ok(row.and_then(|row| {
        Some(AdsChoiceRecord {
            choice: AdsChoice::parse(&row.get::<String, _>("choice"))?,
            decided_at: row.get("decided_at"),
            declines: row.get("declines"),
            next_ask_at: row.get("next_ask_at"),
            reminder_views: row.get("reminder_views"),
            last_view_at: row.get("last_view_at"),
        })
    }))
}

pub async fn save(pool: &SqlitePool, record: &AdsChoiceRecord) -> Result<()> {
    sqlx::query(
        "INSERT INTO ads_choice (id, choice, decided_at, declines, next_ask_at, reminder_views, last_view_at)
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (id) DO UPDATE SET choice = excluded.choice, decided_at = excluded.decided_at,
         declines = excluded.declines, next_ask_at = excluded.next_ask_at,
         reminder_views = excluded.reminder_views, last_view_at = excluded.last_view_at",
    )
    .bind(record.choice.as_str())
    .bind(record.decided_at)
    .bind(record.declines)
    .bind(record.next_ask_at)
    .bind(record.reminder_views)
    .bind(record.last_view_at)
    .execute(pool)
    .await
    .map_err(AppError::from)?;
    Ok(())
}

pub async fn clear(pool: &SqlitePool) -> Result<()> {
    sqlx::query("DELETE FROM ads_choice")
        .execute(pool)
        .await
        .map_err(AppError::from)?;
    Ok(())
}
