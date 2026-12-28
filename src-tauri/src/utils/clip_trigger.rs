#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipAction {
    Save,
    ToggleBuffering,
}

pub fn fire(action: ClipAction, source: &'static str) {
    tauri::async_runtime::spawn(async move {
        let Ok(state) = crate::state::State::get().await else {
            return;
        };
        let clips = state.config_manager.get_config().await.clips;
        if !clips.enabled {
            return;
        }
        let (request, what) = match action {
            ClipAction::Save => {
                if !state.capture_supervisor.is_listening().await {
                    log::warn!("A clip was requested by {source} while the capture engine is not running");
                    state.capture_supervisor.report_not_listening().await;
                    return;
                }
                (
                    norisk_ipc::LauncherToCapture::SaveClip(norisk_ipc::SaveClipRequest {
                        pre_roll_seconds: clips.pre_roll_seconds,
                        post_roll_seconds: clips.post_roll_seconds,
                        reason: norisk_ipc::ClipReason::Manual,
                    }),
                    format!("Clip requested by {source}"),
                )
            }
            ClipAction::ToggleBuffering => {
                let resume = !state.capture_supervisor.buffering_wanted();
                (
                    norisk_ipc::LauncherToCapture::SetBufferEnabled { enabled: resume },
                    format!("Buffering {} by {source}", if resume { "resumed" } else { "paused" }),
                )
            }
        };
        match state.capture_supervisor.send(request) {
            Ok(()) => log::info!("{what}"),
            Err(error) => log::warn!("The clip request from {source} went nowhere: {error}"),
        }
    });
}
