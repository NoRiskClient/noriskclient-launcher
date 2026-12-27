use crate::commands::request_context::account_ctx;
use crate::error::CommandError;
use crate::minecraft::api::core_api::{AccountDeletion, CoreApi};

#[tauri::command]
pub async fn get_account_deletion() -> Result<AccountDeletion, CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(CoreApi::account_deletion(&ctx.token, ctx.is_experimental).await?)
}

#[tauri::command]
pub async fn request_account_deletion() -> Result<AccountDeletion, CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(CoreApi::request_account_deletion(&ctx.token, ctx.is_experimental).await?)
}

#[tauri::command]
pub async fn cancel_account_deletion() -> Result<AccountDeletion, CommandError> {
    let ctx = account_ctx(None).await?;
    Ok(CoreApi::cancel_account_deletion(&ctx.token, ctx.is_experimental).await?)
}
