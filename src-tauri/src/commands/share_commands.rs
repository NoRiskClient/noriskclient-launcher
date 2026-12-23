use crate::error::CommandError;
use crate::voice::service::voice;
use crate::voice::share::{self, OwnShare, ShareAvailability, ShareSource, Watched};
use tauri::{AppHandle, Webview};
use uuid::Uuid;

#[tauri::command]
pub async fn share_availability() -> ShareAvailability {
    share::availability().await
}

#[tauri::command]
pub async fn share_own() -> OwnShare {
    voice().shares().own()
}

#[tauri::command]
pub async fn share_sources(webview: Webview) -> Result<Vec<ShareSource>, CommandError> {
    share::require_call_window(webview.label())?;
    Ok(share::sources().await)
}

#[tauri::command]
pub async fn share_thumbnail(webview: Webview, source: String) -> Result<Option<String>, CommandError> {
    share::require_call_window(webview.label())?;
    Ok(share::thumbnail(&source).await)
}

#[tauri::command]
pub async fn share_start(app: AppHandle, webview: Webview, source: String, quality: String) -> Result<(), CommandError> {
    share::require_call_window(webview.label())?;
    Ok(voice().shares().start(&app, &source, &quality).await?)
}

#[tauri::command]
pub async fn share_set_quality(app: AppHandle, quality: String) -> Result<(), CommandError> {
    Ok(voice().shares().set_quality(&app, &quality)?)
}

#[tauri::command]
pub async fn share_stop(app: AppHandle) {
    voice().shares().stop(&app).await;
}

#[tauri::command]
pub async fn share_watch(app: AppHandle, webview: Webview, sharer: Uuid, offer: String) -> Result<Watched, CommandError> {
    share::require_call_window(webview.label())?;
    Ok(voice().shares().watch(&app, webview.label(), sharer, offer).await?)
}

#[tauri::command]
pub async fn share_unwatch(watch: String) {
    voice().shares().unwatch(&watch);
}
