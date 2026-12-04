use crate::error::{AppError, Result};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const REPORT_NOTE_MAX_CHARACTERS: usize = 200;

const REPORT_TYPE_PACKAGE: &str = "gg.norisk.networking.model.moderation.reports.data";

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReportReason {
    Obscenity,
    HateSpeech,
    CopyrightInfringement,
    PrivacyViolation,
    SpamOrFraud,
    InappropriateForMinors,
    Other,
}

impl ReportReason {
    fn label(self) -> &'static str {
        match self {
            Self::Obscenity => "Obscenity",
            Self::HateSpeech => "Hate speech",
            Self::CopyrightInfringement => "Copyright infringement",
            Self::PrivacyViolation => "Privacy violation",
            Self::SpamOrFraud => "Spam or fraud",
            Self::InappropriateForMinors => "Inappropriate for minors",
            Self::Other => "Other",
        }
    }
}

pub fn report_info(reasons: &[ReportReason], note: &str) -> Result<String> {
    if reasons.is_empty() {
        return Err(AppError::Other(
            "A report needs at least one reason".to_string(),
        ));
    }
    let note = note.trim();
    if note.chars().count() > REPORT_NOTE_MAX_CHARACTERS {
        return Err(AppError::Other(format!(
            "A report note may have at most {REPORT_NOTE_MAX_CHARACTERS} characters"
        )));
    }
    let reasons = reasons
        .iter()
        .map(|reason| reason.label())
        .collect::<Vec<_>>()
        .join(", ");
    Ok(if note.is_empty() {
        format!("Reasons: {reasons}")
    } else {
        format!("Reasons: {reasons}\nNote: {note}")
    })
}

pub fn report_type(name: &str) -> String {
    format!("{REPORT_TYPE_PACKAGE}.{name}")
}

pub fn chat_message_report(
    accused: Uuid,
    message_id: &str,
    reasons: &[ReportReason],
    note: &str,
) -> Result<serde_json::Value> {
    let message_id = message_id.trim();
    if message_id.is_empty() {
        return Err(AppError::Other(
            "A chat report needs a message".to_string(),
        ));
    }
    Ok(serde_json::json!({
        "type": report_type("ChatMessageReport"),
        "accusedId": accused,
        "messageId": message_id,
        "additionalInfo": report_info(reasons, note)?,
    }))
}

pub const PLAYER_REPORT_NOTE_MAX_CHARACTERS: usize = 1000;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlayerReportReason {
    InappropriateName,
    InappropriateSkin,
    InappropriateCosmetic,
    HateSpeech,
    Harassment,
    Cheating,
    SpamOrFraud,
    Other,
}

pub fn player_report(
    accused: Uuid,
    reason: PlayerReportReason,
    note: &str,
) -> Result<serde_json::Value> {
    let note = note.trim();
    if note.chars().count() > PLAYER_REPORT_NOTE_MAX_CHARACTERS {
        return Err(AppError::Other(format!(
            "A report note may have at most {PLAYER_REPORT_NOTE_MAX_CHARACTERS} characters"
        )));
    }
    let mut body = serde_json::json!({
        "type": report_type("PlayerReport"),
        "accusedId": accused,
        "reason": reason,
    });
    if !note.is_empty() {
        body["additionalInfo"] = serde_json::Value::String(note.to_string());
    }
    Ok(body)
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlockedPlayer {
    pub user_id: Uuid,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BlockList {
    pub blocked: Vec<BlockedPlayer>,
}
