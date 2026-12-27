use crate::error::{AppError, CommandError};
use crate::state::{config_state::LauncherConfig, State};
use tauri::command;
use tauri::{AppHandle, Emitter};

type Result<T> = std::result::Result<T, CommandError>;

#[command]
pub async fn get_launcher_config() -> Result<LauncherConfig> {
    let state = State::get().await?;
    let config = state.config_manager.get_config().await;
    Ok(config)
}

#[command]
pub async fn is_experimental_mode() -> Result<bool> {
    Ok(State::get().await?.config_manager.is_experimental_mode().await)
}

#[command]
pub async fn set_launcher_config(app: AppHandle, config: LauncherConfig) -> Result<LauncherConfig> {
    let state = State::get().await?;
    let previous_backend = state.config_manager.get_config().await.backend_domain();

    // Validate concurrent downloads value
    if config.concurrent_downloads == 0 || config.concurrent_downloads > 10 {
        return Err(CommandError::from(AppError::Other(format!(
            "Concurrent downloads must be between 1 and 10 (got: {})",
            config.concurrent_downloads
        ))));
    }

    #[cfg(desktop)]
    let previous_clips = state.config_manager.get_config().await.clips.resolved_output_dir();

    // Set the entire configuration
    state.config_manager.set_config(config.clone()).await?;

    #[cfg(desktop)]
    {
        let next_clips = config.clips.resolved_output_dir();
        if previous_clips != next_clips {
            tauri::async_runtime::spawn_blocking(move || {
                crate::utils::clip_library::adopt_folder(&next_clips, &previous_clips)
            });
        }
    }

    if previous_backend != config.backend_domain() {
        let _ = app.emit("backend:changed", ());
        tauri::async_runtime::spawn(async move {
            if let Err(e) = state.live.reconnect(app, std::sync::Arc::new(crate::live::app::ActiveAccount)).await {
                log::warn!("[Live] Could not follow the backend switch: {e}");
            }
        });
    }

    // Return the updated config
    Ok(config)
}

#[command]
pub fn is_streaming_detected() -> Option<bool> {
    crate::utils::streaming_detect::streaming_detected()
}

#[command]
pub fn get_app_version(app_handle: AppHandle) -> Result<String> {
    Ok(app_handle.package_info().version.to_string())
}

#[tauri::command]
pub async fn get_sandbox_unavailable_reason() -> Option<String> {
    #[cfg(desktop)]
    return crate::minecraft::launch::sandbox_runtime::unavailable_reason().await;
    #[cfg(not(desktop))]
    return Some("Sandboxing is only available on desktop".to_string());
}

#[tauri::command]
pub async fn webview_paints_on_cpu(window: tauri::WebviewWindow) -> bool {
    #[cfg(target_os = "linux")]
    {
        let (answer, paints_on_cpu) = tokio::sync::oneshot::channel();
        let asked = window.with_webview(move |webview| {
            let _ = answer.send(crate::utils::webkit_gpu_linux::paints_on_cpu(&webview.inner()));
        });
        asked.is_ok() && paints_on_cpu.await.unwrap_or(false)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
        false
    }
}
