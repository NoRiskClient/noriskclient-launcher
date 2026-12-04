use crate::commands::request_context::account_ctx;
use crate::error::CommandError;
use crate::minecraft::api::moderation_api::{
    ModerationApi, CHAT_MESSAGE_REPORT_PATH, PLAYER_REPORT_PATH,
};
use crate::minecraft::dto::report::{
    chat_message_report, player_report, BlockedPlayer, PlayerReportReason, ReportReason,
};
use uuid::Uuid;

async fn send_report(path: &str, body: serde_json::Value) -> Result<(), CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(ModerationApi::report(&ctx.token, &ctx.account()?, ctx.is_experimental, path, &body).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn report_chat_message(
    accused: Uuid,
    message_id: String,
    reasons: Vec<ReportReason>,
    note: String,
) -> Result<(), CommandError> {
    let body = chat_message_report(accused, &message_id, &reasons, &note)?;
    send_report(CHAT_MESSAGE_REPORT_PATH, body).await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn report_player(
    accused: Uuid,
    reason: PlayerReportReason,
    note: String,
) -> Result<(), CommandError> {
    send_report(PLAYER_REPORT_PATH, player_report(accused, reason, &note)?).await
}

#[tauri::command(rename_all = "camelCase")]
pub async fn block_player(player: Uuid) -> Result<(), CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(ModerationApi::block(&ctx.token, ctx.is_experimental, &player).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn unblock_player(player: Uuid) -> Result<(), CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(ModerationApi::unblock(&ctx.token, ctx.is_experimental, &player).await?)
}

#[tauri::command]
pub async fn get_blocked_players() -> Result<Vec<BlockedPlayer>, CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(ModerationApi::blocked(&ctx.token, ctx.is_experimental).await?)
}
