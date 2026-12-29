use crate::error::CommandError;
use crate::state::config_state::{PeerVoice, VoiceTuning};
use std::collections::HashMap;
use crate::voice::features::VoiceState;
use crate::voice::service::voice;
use norisk_voice::view::VoiceDevices;
use tauri::AppHandle;
use uuid::Uuid;

#[tauri::command]
pub async fn voice_call(app: AppHandle, players: Vec<Uuid>) -> Result<(), CommandError> {
    Ok(voice().call(&app, players).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn voice_call_chat(app: AppHandle, chat_id: String) -> Result<(), CommandError> {
    Ok(voice().call_chat(&app, chat_id).await?)
}

#[tauri::command]
pub async fn voice_join(app: AppHandle, group: Uuid) -> Result<(), CommandError> {
    Ok(voice().join(&app, group).await?)
}

#[tauri::command]
pub async fn voice_decline(app: AppHandle, group: Uuid) -> Result<(), CommandError> {
    Ok(voice().decline(&app, group).await?)
}

#[tauri::command]
pub async fn voice_invite(app: AppHandle, players: Vec<Uuid>) -> Result<(), CommandError> {
    Ok(voice().invite(&app, players).await?)
}

#[tauri::command]
pub async fn voice_hang_up(app: AppHandle) -> Result<(), CommandError> {
    Ok(voice().hang_up(&app).await?)
}

#[tauri::command]
pub async fn voice_take_over(app: AppHandle) -> Result<(), CommandError> {
    Ok(voice().take_over(&app).await?)
}

#[tauri::command]
pub async fn voice_set_muted(app: AppHandle, muted: bool) -> Result<(), CommandError> {
    Ok(voice().set_muted(&app, muted).await?)
}

#[tauri::command]
pub async fn voice_set_deafened(app: AppHandle, deafened: bool) -> Result<(), CommandError> {
    Ok(voice().set_deafened(&app, deafened).await?)
}

#[tauri::command]
pub async fn voice_state() -> VoiceState {
    voice().view().await
}

#[tauri::command]
pub async fn voice_devices() -> Result<VoiceDevices, CommandError> {
    Ok(voice().devices().await?)
}

#[tauri::command]
pub async fn voice_set_devices(app: AppHandle, input: Option<String>, output: Option<String>) -> Result<(), CommandError> {
    Ok(voice().set_devices(&app, input, output).await?)
}

#[tauri::command]
pub async fn voice_tuning() -> Result<VoiceTuning, CommandError> {
    Ok(voice().tuning().await?)
}

#[tauri::command]
pub async fn voice_set_tuning(tuning: VoiceTuning) -> Result<(), CommandError> {
    Ok(voice().set_tuning(tuning).await?)
}

#[tauri::command]
pub async fn voice_peers() -> Result<HashMap<Uuid, PeerVoice>, CommandError> {
    Ok(voice().peers().await?)
}

#[tauri::command]
pub async fn voice_set_peer(player: Uuid, peer: PeerVoice) -> Result<(), CommandError> {
    Ok(voice().set_peer(player, peer).await?)
}

#[tauri::command]
pub async fn voice_start_mic_test(app: AppHandle) -> Result<(), CommandError> {
    Ok(voice().start_mic_test(&app).await?)
}

#[tauri::command]
pub async fn voice_stop_mic_test(app: AppHandle) {
    voice().stop_mic_test(&app).await;
}
