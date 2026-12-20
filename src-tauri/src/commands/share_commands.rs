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
pub async fn share_sources() -> Vec<ShareSource> {
    share::sources().await
}

#[tauri::command]
pub async fn share_thumbnail(source: String) -> Option<String> {
    share::thumbnail(&source).await
}

#[tauri::command]
pub async fn share_start(app: AppHandle, source: String, quality: String) -> Result<(), CommandError> {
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
    Ok(voice().shares().watch(&app, webview.label(), sharer, offer).await?)
}

#[tauri::command]
pub async fn share_unwatch(watch: String) {
    voice().shares().unwatch(&watch);
}
