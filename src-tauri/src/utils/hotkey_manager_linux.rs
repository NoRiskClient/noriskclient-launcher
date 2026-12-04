use std::sync::Mutex;

use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;
use tokio::sync::oneshot;

use crate::error::Result;
use crate::state::config_state::ClipConfig;

const SAVE_ID: &str = "save-clip";
const TOGGLE_ID: &str = "toggle-buffering";

struct Registration {
    wanted: Vec<String>,
    stop: oneshot::Sender<()>,
}

static CURRENT: Mutex<Option<Registration>> = Mutex::new(None);

pub fn apply(app: &tauri::AppHandle, config: &ClipConfig) -> Result<Vec<String>> {
    let wanted = if config.enabled {
        vec![config.hotkey_save.clone(), config.hotkey_toggle.clone()]
    } else {
        Vec::new()
    };
    let mut current = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    if current.as_ref().is_some_and(|registration| registration.wanted == wanted) {
        return Ok(live(&wanted));
    }
    if let Some(previous) = current.take() {
        let _ = previous.stop.send(());
    }
    if live(&wanted).is_empty() {
        return Ok(Vec::new());
    }
    let (stop, stopped) = oneshot::channel();
    let (save, toggle) = (wanted[0].clone(), wanted[1].clone());
    let app_id = app.config().identifier.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = listen(&app_id, &save, &toggle, stopped).await {
            log::warn!("Clip hotkeys are unavailable because the desktop has no global shortcut portal: {error}");
        }
    });
    *current = Some(Registration { wanted: wanted.clone(), stop });
    Ok(live(&wanted))
}

pub fn clear() {
    if let Some(previous) = CURRENT.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = previous.stop.send(());
    }
}

fn live(wanted: &[String]) -> Vec<String> {
    wanted.iter().filter(|key| !key.trim().is_empty()).cloned().collect()
}

async fn register(app_id: &str) {
    static REGISTERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if REGISTERED.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let outcome = match app_id.parse::<ashpd::AppID>() {
        Ok(id) => ashpd::register_host_app(id).await.map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    match outcome {
        Ok(()) => REGISTERED.store(true, std::sync::atomic::Ordering::Release),
        Err(error) => log::debug!("Could not register {app_id} with the desktop portal: {error}"),
    }
}

async fn listen(app_id: &str, save: &str, toggle: &str, mut stopped: oneshot::Receiver<()>) -> ashpd::Result<()> {
    register(app_id).await;
    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session().await?;
    let mut shortcuts = Vec::new();
    for (id, description, binding) in [(SAVE_ID, "Save a clip", save), (TOGGLE_ID, "Pause or resume clip recording", toggle)] {
        if binding.trim().is_empty() {
            continue;
        }
        let trigger = portal_trigger(binding);
        if trigger.is_none() {
            log::warn!("'{binding}' cannot be suggested to the desktop; assign the shortcut in the system settings instead");
        }
        shortcuts.push(NewShortcut::new(id, description).preferred_trigger(trigger.as_deref()));
    }
    let bound = portal.bind_shortcuts(&session, &shortcuts, None).await?.response()?;
    for shortcut in bound.shortcuts() {
        log::info!("Clip shortcut {} is bound to '{}'", shortcut.id(), shortcut.trigger_description());
    }
    let mut activated = portal.receive_activated().await?;
    loop {
        tokio::select! {
            _ = &mut stopped => break,
            event = activated.next() => {
                let Some(event) = event else { break };
                match event.shortcut_id() {
                    SAVE_ID => pressed(0),
                    TOGGLE_ID => pressed(1),
                    other => log::debug!("Ignoring the shortcut {other}"),
                }
            }
        }
    }
    let _ = session.close().await;
    Ok(())
}

fn portal_trigger(binding: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut key = None;
    for part in binding.split('+').map(str::trim).filter(|part| !part.is_empty()) {
        match part {
            "Ctrl" | "Control" => parts.push("CTRL".to_string()),
            "Shift" => parts.push("SHIFT".to_string()),
            "Alt" => parts.push("ALT".to_string()),
            "Super" | "Meta" | "Cmd" => parts.push("LOGO".to_string()),
            other if other.to_lowercase().starts_with("mouse") => return None,
            other if other.len() == 1 => key = Some(other.to_lowercase()),
            other => key = Some(other.to_string()),
        }
    }
    parts.push(key?);
    Some(parts.join("+"))
}

fn pressed(tag: u8) {
    tauri::async_runtime::spawn(async move {
        let Ok(state) = crate::state::State::get().await else {
            return;
        };
        let clips = state.config_manager.get_config().await.clips;
        if !clips.enabled {
            return;
        }
        let (request, what) = match tag {
            0 => {
                if !state.capture_supervisor.is_listening().await {
                    log::warn!("Clip hotkey pressed while the capture engine is not running");
                    state.capture_supervisor.report_not_listening().await;
                    return;
                }
                (
                    norisk_ipc::LauncherToCapture::SaveClip(norisk_ipc::SaveClipRequest {
                        pre_roll_seconds: clips.pre_roll_seconds,
                        post_roll_seconds: clips.post_roll_seconds,
                        reason: norisk_ipc::ClipReason::Manual,
                    }),
                    "Clip requested by hotkey",
                )
            }
            _ => {
                let resume = !state.capture_supervisor.buffering_wanted();
                (
                    norisk_ipc::LauncherToCapture::SetBufferEnabled { enabled: resume },
                    if resume { "Buffering resumed by hotkey" } else { "Buffering paused by hotkey" },
                )
            }
        };
        match state.capture_supervisor.send(request) {
            Ok(()) => log::info!("{what}"),
            Err(error) => log::warn!("Clip hotkey went nowhere: {error}"),
        }
    });
}
