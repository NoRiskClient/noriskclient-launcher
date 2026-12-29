use crate::error::{AppError, Result};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

pub const LABEL: &str = "friends";
const CHAT_PREFIX: &str = "chat_";
pub const OPEN_EVENT: &str = "friends-window:open";

static OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub fn is_friends_or_chat(label: &str) -> bool {
    label == LABEL || label.starts_with(CHAT_PREFIX)
}

pub async fn open(app: &AppHandle) -> Result<()> {
    let _opening = OPENING.lock().await;

    if let Some(window) = app.get_window(LABEL) {
        crate::utils::window_focus::bring_to_front(&window)
            .map_err(|e| AppError::Other(format!("Failed to bring the friends window to front: {e}")))?;
        return Ok(());
    }

    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("friends-window.html".into()))
        .title("Friends")
        .inner_size(1240.0, 720.0)
        .min_inner_size(360.0, 480.0)
        .decorations(false)
        .disable_drag_drop_handler()
        .center()
        .visible(false)
        .on_page_load(|webview, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Started {
                crate::ads::host_page_reloaded(webview.app_handle(), LABEL);
            }
        })
        .build()
        .map_err(|e| AppError::Other(format!("Failed to open the friends window: {e}")))?;

    let _ = app.emit(OPEN_EVENT, true);
    Ok(())
}

pub fn destroyed(app: &AppHandle, label: &str) {
    if label == LABEL {
        let _ = app.emit(OPEN_EVENT, false);
    }
}

pub async fn open_chat(app: &AppHandle, friend_uuid: uuid::Uuid) -> Result<()> {
    let _opening = OPENING.lock().await;
    let label = format!("{CHAT_PREFIX}{}", friend_uuid.simple());

    if let Some(window) = app.get_window(&label) {
        crate::utils::window_focus::bring_to_front(&window)
            .map_err(|e| AppError::Other(format!("Failed to bring the chat window to front: {e}")))?;
        return Ok(());
    }

    let url = format!("friends-window.html?chat={friend_uuid}");
    WebviewWindowBuilder::new(app, &label, WebviewUrl::App(url.into()))
        .title("Chat")
        .inner_size(420.0, 640.0)
        .min_inner_size(320.0, 400.0)
        .decorations(false)
        .visible(false)
        .build()
        .map_err(|e| AppError::Other(format!("Failed to open the chat window: {e}")))?;

    Ok(())
}
