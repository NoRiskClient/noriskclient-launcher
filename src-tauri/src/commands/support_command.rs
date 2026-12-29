use crate::error::CommandError;
use crate::support::handler::ActionOutcome;
use crate::support::{require_main_window, service};
use crate::support::types::{PrepareResult, SubmitResponse, SupportRequestInfo};
use crate::utils::security_utils::mask_sensitive_data;
use log::warn;
use tauri::{AppHandle, Emitter, Webview};
use uuid::Uuid;

#[tauri::command]
pub async fn support_request_fetch(
    webview: Webview,
    code: String,
    try_other_accounts: Option<bool>,
) -> Result<SupportRequestInfo, CommandError> {
    require_main_window(webview.label())?;
    let loaded = service::fetch(&code, try_other_accounts.unwrap_or(false)).await;
    if let Err(e) = &loaded {
        warn!(
            "[Support] Request could not be loaded: {}",
            mask_sensitive_data(&e.to_string())
        );
    }
    Ok(loaded?)
}

#[tauri::command]
pub async fn support_request_prepare(
    webview: Webview,
    app: AppHandle,
    code: String,
    profile_id: Option<Uuid>,
    account_id: Uuid,
) -> Result<PrepareResult, CommandError> {
    require_main_window(webview.label())?;
    let step = |step| {
        let _ = app.emit("support:prepare_step", step);
    };
    Ok(service::prepare(&code, profile_id, account_id, step).await?)
}

#[tauri::command]
pub async fn support_request_execute_action(
    webview: Webview,
    code: String,
    index: usize,
) -> Result<ActionOutcome, CommandError> {
    require_main_window(webview.label())?;
    Ok(service::execute_action(&code, index).await?)
}

#[tauri::command]
pub async fn support_request_submit(
    webview: Webview,
    app: AppHandle,
    code: String,
    selection: Vec<usize>,
) -> Result<SubmitResponse, CommandError> {
    require_main_window(webview.label())?;
    let launcher_version = app.package_info().version.to_string();
    Ok(service::submit(&code, selection, launcher_version).await?)
}

#[tauri::command]
pub async fn support_request_decline(
    webview: Webview,
    code: String,
) -> Result<(), CommandError> {
    require_main_window(webview.label())?;
    Ok(service::decline(&code).await?)
}

#[tauri::command]
pub async fn support_request_close(
    webview: Webview,
    code: String,
) -> Result<(), CommandError> {
    require_main_window(webview.label())?;
    Ok(service::close(&code).await?)
}
