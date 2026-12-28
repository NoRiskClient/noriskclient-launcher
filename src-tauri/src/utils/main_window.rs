use tauri::{AppHandle, CloseRequestApi, Emitter, Manager, Runtime, Window};

use crate::utils::quit_hold::SANDBOXED_GAMES;

pub const LABEL: &str = "main";

pub fn window<R: Runtime>(app: &AppHandle<R>) -> Option<Window<R>> {
    app.get_window(LABEL)
}

pub fn is_main(label: &str) -> bool {
    label == LABEL
}

pub fn show<R: Runtime>(app: &AppHandle<R>) {
    SANDBOXED_GAMES.stay_open();
    match window(app) {
        Some(window) => {
            if let Err(e) = crate::utils::window_focus::bring_to_front(&window) {
                log::error!("Failed to bring the main window to the front: {e}");
            }
        }
        None => log::info!("Main window not available yet; nothing to show"),
    }
}

pub fn toggle<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = window(app) else {
        log::warn!("Main window not available; nothing to toggle");
        return;
    };
    let in_front = window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false);
    if !in_front {
        show(app);
    } else if let Err(e) = window.hide() {
        log::error!("Failed to hide the main window: {e}");
    }
}

pub fn close_requested<R: Runtime>(window: &Window<R>, api: &CloseRequestApi) {
    if window.label() != LABEL {
        return;
    }
    api.prevent_close();
    log::info!("[Exit] Main window close requested");
    if !crate::state::config_state::closes_to_tray() {
        quit(window.app_handle());
    } else if let Err(e) = window.hide() {
        log::error!("Failed to hide the main window on close: {e}");
    }
}

pub fn quit<R: Runtime>(app: &AppHandle<R>) {
    if app.get_webview_window(crate::commands::clip_commands::EDITOR_LABEL).is_some()
        && app.emit_to(LABEL, "quit_requested", ()).is_ok()
    {
        return;
    }
    app.exit(0);
}

pub fn hide_until_games_end<R: Runtime>(app: &AppHandle<R>) -> bool {
    let handle = app.clone();
    if !SANDBOXED_GAMES.quit_after_games(move || handle.exit(0)) {
        return false;
    }
    log::info!("[Exit] A sandboxed game is running, quitting once it has ended");
    if let Some(Err(e)) = window(app).map(|window| window.hide()) {
        log::error!("Failed to hide the main window: {e}");
    }
    true
}
