use crate::error::CommandError;
use crate::live::app::ActiveAccount;
use crate::state::state_manager::State;
use std::sync::Arc;

#[tauri::command]
pub async fn connect_live(app: tauri::AppHandle) -> Result<bool, CommandError> {
    Ok(State::get().await?.live.connect(app, Arc::new(ActiveAccount)).await?)
}

#[tauri::command]
pub async fn disconnect_live(app: tauri::AppHandle) -> Result<(), CommandError> {
    State::get().await?.live.disconnect().await;
    #[cfg(desktop)]
    crate::voice::service::signed_out(&app);
    #[cfg(not(desktop))]
    let _ = app;
    Ok(())
}

#[tauri::command]
pub async fn is_live_connected() -> Result<bool, CommandError> {
    Ok(State::get().await?.live.is_connected().await)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn send_typing_indicator(chat_id: String) -> Result<(), CommandError> {
    Ok(State::get().await?.live.send_typing(chat_id).await?)
}
