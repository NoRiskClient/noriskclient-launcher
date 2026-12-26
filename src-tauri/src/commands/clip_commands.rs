use serde::Serialize;

use crate::error::CommandError;
use crate::state::State;
use norisk_ipc::{
    AudioDeviceInfo, CaptureState, ClipCodec, EncoderCapability, EncoderPreference,
    LauncherToCapture,
};

#[tauri::command]
pub fn capture_supported() -> bool {
    #[cfg(target_os = "macos")]
    return norisk_capture::macos::capture_supported();
    #[cfg(not(target_os = "macos"))]
    cfg!(any(windows, target_os = "linux"))
}

#[derive(Serialize)]
pub struct CaptureStatus {
    pub running: bool,
    pub state: CaptureState,
    pub blocked_by_fullscreen: bool,
    pub engine_version: Option<String>,
    pub adapter: Option<String>,
    pub available_encoders: Vec<EncoderPreference>,
    pub capabilities: Vec<EncoderCapability>,
    pub active_codec: Option<ClipCodec>,
    pub active_encoder: Option<EncoderPreference>,
    pub capture_method: Option<norisk_ipc::CaptureMethod>,
    pub capture_fps: f32,
    pub dropped_frames: u64,
    pub retry_in_seconds: Option<u32>,
    pub last_error: Option<norisk_ipc::CaptureError>,
    pub audio_devices: Vec<AudioDeviceInfo>,
    pub microphones: Vec<AudioDeviceInfo>,
    pub supports_game_only_audio: bool,
    pub runtime: crate::utils::capture_runtime::RuntimeState,
}

#[tauri::command]
pub async fn clip_hotkey_configure() -> bool {
    #[cfg(target_os = "linux")]
    {
        return crate::utils::hotkey_manager::configure();
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[tauri::command]
pub async fn clip_hotkey_setup(app: tauri::AppHandle) -> Option<serde_json::Value> {
    #[cfg(target_os = "linux")]
    {
        let state = crate::state::State::get().await.ok()?;
        let clips = state.config_manager.get_config().await.clips;
        return serde_json::to_value(crate::utils::hotkey_manager::setup(&app.config().identifier, &clips)).ok();
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = app;
        None
    }
}

#[tauri::command]
pub async fn clip_media_base_url() -> Option<String> {
    #[cfg(target_os = "linux")]
    return crate::utils::media_server::base_url().await;
    #[cfg(not(target_os = "linux"))]
    None
}

#[tauri::command]
pub async fn capture_release_hotkeys(#[allow(unused)] app: tauri::AppHandle) -> Result<(), CommandError> {
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    crate::utils::hotkey_manager::clear();
    Ok(())
}

#[tauri::command]
pub async fn capture_apply_settings(
    app: tauri::AppHandle,
    restart: Option<bool>,
) -> Result<Vec<String>, CommandError> {
    let state = State::get().await?;
    let clips = state.config_manager.get_config().await.clips;

    if !clips.enabled {
        #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
        crate::utils::hotkey_manager::clear();
        state.capture_supervisor.stop().await;
        return Ok(Vec::new());
    }

    #[cfg(target_os = "macos")]
    if restart == Some(true) {
        state.capture_supervisor.finish_shutdown().await;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = restart;
    Ok(bring_up(&app, &clips).await?)
}

pub fn start_on_launch(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        crate::utils::capture_runtime::remove_legacy_install_files();

        let Ok(state) = State::get().await else {
            return;
        };
        let clips = state.config_manager.get_config().await.clips;
        if !capture_supported() || !clips.enabled {
            log::debug!("Clip system disabled; not starting the capture engine");
            return;
        }

        let clip_dir = clips.resolved_output_dir();
        let _ = tokio::task::spawn_blocking(move || {
            crate::utils::clip_library::tidy_clip_folder(&clip_dir);
            crate::utils::clip_media::tidy(
                &crate::utils::clip_media::media_dir(),
                &crate::utils::clip_library::meta_dir(),
            );
        })
        .await;

        match bring_up(&app, &clips).await {
            Ok(keys) => log::info!("Clip system ready, hotkeys: {keys:?}"),
            Err(e) => log::error!("Clip system could not be started: {e}"),
        }
    });
}

pub async fn bring_up(
    app: &tauri::AppHandle,
    clips: &crate::state::config_state::ClipConfig,
) -> crate::error::Result<Vec<String>> {
    let state = State::get().await?;

    #[cfg(target_os = "macos")]
    {
        if !capture_supported() {
            return Err(crate::error::AppError::Other("Clips require macOS 15 or newer.".into()));
        }
        if let Some(permissions) = super::capture_permissions::read_permissions(None).await? {
            let microphone_missing = permissions.microphone_required && !permissions.microphone;
            if !permissions.screen_recording || !permissions.input_monitoring || microphone_missing {
                return Err(crate::error::AppError::Other("Grant the required permissions in Settings > Clips > macOS permissions, then retry capture.".into()));
            }
        }
    }

    state.capture_supervisor.attach_app(app.clone()).await;

    if let Err(e) = crate::utils::clip_overlay::create(app) {
        log::error!("Could not create the clip overlay: {e}");
    }

    let engine = crate::utils::capture_runtime::ensure_engine().await?;
    state.capture_supervisor.start(engine).await?;
    state
        .capture_supervisor
        .send(LauncherToCapture::Configure(clips.to_capture_config()))?;

    adopt_running_game(&state);
    crate::utils::game_watch::spawn();

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    let registered = crate::utils::hotkey_manager::apply(app, clips)?;
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let registered = Vec::new();

    Ok(registered)
}

fn adopt_running_game(state: &crate::state::State) {
    if state.capture_supervisor.attached().is_some() {
        return;
    }

    let Some(pid) = crate::utils::window_finder::find_running_game() else {
        log::debug!("No game running; the engine will wait for one");
        return;
    };

    log::info!("Found a game already running (pid {pid}); attaching");
    if let Err(e) = state
        .capture_supervisor
        .attach_game(pid, "Minecraft".to_string())
    {
        log::warn!("Could not attach to the running game: {e}");
    }
}

#[tauri::command]
pub async fn capture_status() -> Result<CaptureStatus, CommandError> {
    let state = State::get().await?;
    let supervisor = &state.capture_supervisor;

    let current = supervisor.state().await;
    let ready = supervisor.ready_info().await;
    let active = supervisor.active_encoder().await;
    let live = supervisor.last_status().await;
    let audio = ready
        .as_ref()
        .map(|r| {
            (
                r.audio_devices.clone(),
                r.microphones.clone(),
                r.supports_game_only_audio,
            )
        })
        .unwrap_or_default();

    Ok(CaptureStatus {
        running: supervisor.is_running().await,
        state: current,
        blocked_by_fullscreen: current == CaptureState::BlockedFullscreenExclusive,
        engine_version: ready.as_ref().map(|r| r.engine_version.clone()),
        adapter: ready.as_ref().map(|r| r.adapter.clone()),
        available_encoders: ready
            .as_ref()
            .map(|r| r.available_encoders.clone())
            .unwrap_or_default(),
        capabilities: ready.map(|r| r.capabilities).unwrap_or_default(),
        active_codec: active.map(|(codec, _)| codec),
        active_encoder: active.map(|(_, encoder)| encoder),
        capture_method: live.as_ref().and_then(|s| s.capture_method),
        capture_fps: live.as_ref().map_or(0.0, |s| s.capture_fps),
        dropped_frames: live.as_ref().map_or(0, |s| s.dropped_frames),
        retry_in_seconds: live.as_ref().and_then(|s| s.retry_in_seconds),
        last_error: supervisor.last_error().await,
        audio_devices: audio.0,
        microphones: audio.1,
        supports_game_only_audio: audio.2,
        runtime: crate::utils::capture_runtime::state(),
    })
}

#[tauri::command]
pub async fn capture_encoder_capabilities() -> Result<Vec<EncoderCapability>, CommandError> {
    use std::time::Duration;

    let state = State::get().await?;
    let supervisor = &state.capture_supervisor;

    if !capture_supported() { return Ok(Vec::new()); }
    if let Some(ready) = supervisor.ready_info().await {
        if !ready.capabilities.is_empty() {
            return Ok(ready.capabilities);
        }
    }

    let Some(engine) = crate::utils::capture_runtime::installed_engine() else {
        log::debug!("Capture runtime is not installed yet; encoder capabilities come after enabling clips");
        return Ok(Vec::new());
    };

    let was_running = supervisor.is_running().await;
    supervisor.start(engine).await?;

    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    let mut capabilities = Vec::new();
    while std::time::Instant::now() < deadline && supervisor.is_running().await {
        if let Some(ready) = supervisor.ready_info().await {
            if !ready.capabilities.is_empty() {
                capabilities = ready.capabilities;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    if !was_running && !state.config_manager.get_config().await.clips.enabled {
        supervisor.stop().await;
    }

    if capabilities.is_empty() {
        log::warn!("The capture engine did not report its encoder capabilities in time");
    }
    Ok(capabilities)
}

#[tauri::command]
pub async fn capture_show_overlay(app: tauri::AppHandle) -> Result<(), CommandError> {
    crate::utils::clip_overlay::show(&app);
    Ok(())
}

#[tauri::command]
pub async fn capture_overlay_presentation() -> crate::utils::clip_overlay::Presentation {
    crate::utils::clip_overlay::presentation()
}

#[tauri::command]
pub async fn capture_notify(summary: String, body: String) -> Result<(), CommandError> {
    #[cfg(target_os = "linux")]
    if let Err(error) = crate::utils::clip_overlay::notify(&summary, &body).await {
        log::warn!("Could not show the clip notification: {error}");
        return Err(error.into());
    }
    #[cfg(target_os = "linux")]
    log::debug!("Showed the clip notification");
    #[cfg(not(target_os = "linux"))]
    let _ = (summary, body);
    Ok(())
}

#[tauri::command]
pub async fn capture_native_toast(
    app: tauri::AppHandle,
    summary: String,
    body: String,
    failed: bool,
    accent: String,
) -> Result<(), CommandError> {
    #[cfg(target_os = "linux")]
    app.run_on_main_thread(move || crate::utils::clip_toast_x11::show(&summary, &body, failed, &accent))
        .map_err(|e| CommandError::from(crate::error::AppError::Other(e.to_string())))?;
    #[cfg(not(target_os = "linux"))]
    let _ = (app, summary, body, failed, accent);
    Ok(())
}

#[tauri::command]
pub async fn capture_hide_overlay(app: tauri::AppHandle) -> Result<(), CommandError> {
    crate::utils::clip_overlay::hide(&app);
    Ok(())
}

#[tauri::command]
pub async fn clip_list() -> Result<Vec<crate::utils::clip_library::ClipEntry>, CommandError> {
    let dir = clip_dir().await?;
    Ok(crate::utils::clip_library::list(&dir)?)
}

#[tauri::command]
pub async fn clip_storage_usage() -> Result<crate::utils::clip_library::StorageUsage, CommandError> {
    let state = State::get().await?;
    let config = state.config_manager.get_config().await;
    let clips = &config.clips;
    Ok(crate::utils::clip_library::usage(
        &clips.resolved_output_dir(),
        clips.max_storage_gb,
    )?)
}

#[tauri::command]
pub async fn clip_delete(app: tauri::AppHandle, path: std::path::PathBuf) -> Result<(), CommandError> {
    refuse_while_editing(&app, &path)?;
    let dir = clip_dir().await?;
    crate::utils::clip_library::delete(&dir, &path)?;
    log::info!("Deleted clip {}", path.display());
    crate::commands::analytics_command::track("clip_deleted", serde_json::json!({}));
    Ok(())
}

#[tauri::command]
pub async fn clip_reveal(path: std::path::PathBuf) -> Result<(), CommandError> {
    let dir = clip_dir().await?;
    let canonical = path
        .canonicalize()
        .map_err(|e| crate::error::AppError::Other(format!("that clip no longer exists: {e}")))?;
    if !canonical.starts_with(
        dir.canonicalize()
            .map_err(|e| crate::error::AppError::Other(format!("clip folder is unreadable: {e}")))?,
    ) {
        return Err(crate::error::AppError::Other(
            "refusing to reveal a file outside the clip folder".into(),
        )
        .into());
    }

    Ok(crate::utils::file_utils::reveal_in_file_manager(canonical).await?)
}

#[tauri::command]
pub async fn clip_prepare_preview(
    path: std::path::PathBuf,
    waveform_only: Option<bool>,
) -> Result<(), CommandError> {
    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;

    let state = State::get().await?;
    engine_running(&state).await?;
    state
        .capture_supervisor
        .send(LauncherToCapture::PrepareAudioPreview(
            norisk_ipc::AudioPreviewRequest {
                source,
                waveform_only: waveform_only.unwrap_or(false),
            },
        ))?;
    Ok(())
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ClipEdit {
    shape: norisk_ipc::ClipShape,
    focus_x: Option<f32>,
    focus_y: Option<f32>,
    backdrop: bool,
    overlays: Vec<norisk_ipc::ClipOverlay>,
    start_seconds: Option<f64>,
    end_seconds: Option<f64>,
    video_start_seconds: Option<f64>,
    video_end_seconds: Option<f64>,
    levels: Vec<norisk_ipc::TrackLevel>,
    removed: Vec<norisk_ipc::Span>,
    blanked: Vec<norisk_ipc::Span>,
    muted: Vec<norisk_ipc::TrackCut>,
    zooms: Vec<norisk_ipc::ZoomSpan>,
    speeds: Vec<norisk_ipc::SpeedSpan>,
    fade_in_seconds: f64,
    fade_out_seconds: f64,
    transitions: Vec<norisk_ipc::Transition>,
    effects: Vec<norisk_ipc::EffectSpan>,
    bitrate_kbps: Option<u32>,
    max_bytes: Option<u64>,
    keep_tracks: bool,
    music: Option<ClipSong>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClipSong {
    file: String,
    from_seconds: f64,
    volume: u32,
    fade_seconds: f64,
}

impl ClipSong {
    fn track(self) -> crate::error::Result<Option<norisk_ipc::MusicTrack>> {
        use crate::utils::clip_media::{media_dir, stored, MediaKind};

        if self.volume == 0 {
            return Ok(None);
        }
        let mut track = norisk_ipc::MusicTrack {
            path: stored(&media_dir(), &self.file, MediaKind::Song)?,
            from_seconds: self.from_seconds,
            volume: self.volume.min(norisk_ipc::MusicTrack::MAX_VOLUME),
            fade_seconds: self.fade_seconds,
        };
        (track.from_seconds, track.fade_seconds) = (track.starts_at(), track.fade());
        Ok(Some(track))
    }
}

impl ClipEdit {
    fn request(
        self,
        source: std::path::PathBuf,
        destination: std::path::PathBuf,
        duration: Option<f64>,
    ) -> crate::error::Result<norisk_ipc::ExportVerticalRequest> {
        let within = |seconds: Option<f64>| seconds.map(|s| within_clip(s, duration));
        Ok(norisk_ipc::ExportVerticalRequest {
            source,
            destination,
            shape: self.shape,
            focus_x: self.focus_x.map(unit),
            focus_y: self.focus_y.map(unit),
            backdrop: self.backdrop,
            overlays: self
                .overlays
                .into_iter()
                .map(|overlay| with_picture(tidy_overlay(overlay, duration)))
                .collect::<crate::error::Result<_>>()?,
            start_seconds: within(self.start_seconds),
            end_seconds: within(self.end_seconds),
            video_start_seconds: within(self.video_start_seconds),
            video_end_seconds: within(self.video_end_seconds),
            levels: self.levels,
            removed: self.removed,
            blanked: self.blanked,
            muted: self.muted,
            zooms: crate::utils::clip_effects::tidy_zooms(self.zooms, duration),
            speeds: crate::utils::clip_effects::tidy_speeds(self.speeds, duration),
            fade_in_seconds: crate::utils::clip_effects::fade(self.fade_in_seconds),
            fade_out_seconds: crate::utils::clip_effects::fade(self.fade_out_seconds),
            transitions: crate::utils::clip_effects::tidy_transitions(self.transitions, duration),
            effects: crate::utils::clip_effects::tidy_effects(self.effects, duration),
            bitrate_kbps: self.bitrate_kbps,
            max_bytes: self.max_bytes,
            keep_tracks: self.keep_tracks && self.max_bytes.is_none(),
            music: self.music.map(ClipSong::track).transpose()?.flatten(),
            ..Default::default()
        })
    }
}

#[tauri::command]
pub async fn clip_export_vertical(
    path: std::path::PathBuf,
    edit: Option<ClipEdit>,
) -> Result<std::path::PathBuf, CommandError> {
    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;
    let edit = edit.unwrap_or_default();
    let duration = clip_duration(&source).await;

    let state = State::get().await?;
    let destination = crate::utils::clip_library::shaped_destination(&dir, &source, edit.shape)?;
    let request = edit.request(source, destination.clone(), duration).inspect_err(|_| {
        crate::utils::clip_library::release_destination(&destination);
    })?;
    dispatch(&state, &destination, LauncherToCapture::ExportVertical(request)).await?;

    Ok(destination)
}

async fn engine_running(state: &State) -> crate::error::Result<()> {
    if state.capture_supervisor.is_running().await {
        return Ok(());
    }
    Err(crate::error::AppError::ClipEngineOff)
}

async fn dispatch(
    state: &State,
    destination: &std::path::Path,
    command: LauncherToCapture,
) -> crate::error::Result<()> {
    engine_running(state)
        .await
        .and_then(|()| state.capture_supervisor.send(command))
        .inspect_err(|_| {
            crate::utils::clip_library::release_destination(destination);
        })
}

async fn clip_duration(source: &std::path::Path) -> Option<f64> {
    let source = source.to_path_buf();
    tokio::task::spawn_blocking(move || crate::utils::clip_library::read_details(&source))
        .await
        .ok()
        .flatten()
        .map(|details| details.duration_seconds as f64)
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
}

fn within_clip(seconds: f64, duration: Option<f64>) -> f64 {
    if !seconds.is_finite() {
        return seconds;
    }
    let seconds = seconds.max(0.0);
    duration.map_or(seconds, |duration| seconds.min(duration))
}

fn unit(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

const BLUR_STRENGTH: (u32, u32) = (1, 64);
const ARROW_THICKNESS: (u32, u32) = (1, 32);
const TEXT_SIZE: (u32, u32) = (8, 240);

fn with_picture(mut overlay: norisk_ipc::ClipOverlay) -> crate::error::Result<norisk_ipc::ClipOverlay> {
    use crate::utils::clip_media::{found, media_dir, stored, FoundMedia, MediaKind};

    match &mut overlay.kind {
        norisk_ipc::OverlayKind::Sticker { image, motion } => {
            FoundMedia { path: *image, motion: *motion } =
                found(&media_dir(), &image.to_string_lossy(), MediaKind::Picture)?;
        }
        norisk_ipc::OverlayKind::Text { emojis, .. } => {
            for emoji in emojis {
                emoji.image = stored(&media_dir(), &emoji.image.to_string_lossy(), MediaKind::Picture)?;
            }
        }
        _ => {}
    }
    Ok(overlay)
}

fn tidy_overlay(
    overlay: norisk_ipc::ClipOverlay,
    duration: Option<f64>,
) -> norisk_ipc::ClipOverlay {
    use norisk_ipc::OverlayKind;

    let left = unit(overlay.left);
    let top = unit(overlay.top);
    let kind = match overlay.kind {
        OverlayKind::Blur { strength } => OverlayKind::Blur {
            strength: strength.clamp(BLUR_STRENGTH.0, BLUR_STRENGTH.1),
        },
        OverlayKind::Arrow { colour, thickness, towards } => OverlayKind::Arrow {
            colour,
            thickness: thickness.clamp(ARROW_THICKNESS.0, ARROW_THICKNESS.1),
            towards,
        },
        OverlayKind::Text { content, size, colour, align, vertical, style, emojis } => OverlayKind::Text {
            content,
            size: size.clamp(TEXT_SIZE.0, TEXT_SIZE.1),
            colour,
            align,
            vertical,
            style,
            emojis,
        },
        other => other,
    };

    norisk_ipc::ClipOverlay {
        kind,
        left,
        top,
        width: unit(overlay.width).min(1.0 - left),
        height: unit(overlay.height).min(1.0 - top),
        start_seconds: within_clip(overlay.start_seconds, duration),
        end_seconds: within_clip(overlay.end_seconds, duration),
    }
}

#[tauri::command]
pub async fn clip_export_gif(
    path: std::path::PathBuf,
    edit: Option<ClipEdit>,
) -> Result<std::path::PathBuf, CommandError> {
    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;

    let state = State::get().await?;
    let duration = match edit {
        Some(_) => clip_duration(&source).await,
        None => None,
    };
    let destination = crate::utils::clip_library::gif_destination(&dir, &source)?;
    let edit = edit
        .map(|edit| ClipEdit { music: None, ..edit }.request(source.clone(), destination.clone(), duration))
        .transpose()
        .inspect_err(|_| crate::utils::clip_library::release_destination(&destination))?
        .map(Box::new);
    dispatch(
        &state,
        &destination,
        LauncherToCapture::ExportGif(norisk_ipc::ExportGifRequest {
            source,
            destination: destination.clone(),
            edit,
        }),
    )
    .await?;

    Ok(destination)
}

#[tauri::command]
pub async fn clip_cancel_export(destination: std::path::PathBuf) -> Result<(), CommandError> {
    let state = State::get().await?;
    engine_running(&state).await?;
    state
        .capture_supervisor
        .send(LauncherToCapture::CancelExport { destination })?;
    Ok(())
}

#[tauri::command]
pub async fn clip_trim(
    path: std::path::PathBuf,
    start_seconds: f64,
    end_seconds: f64,
    video_start_seconds: Option<f64>,
    video_end_seconds: Option<f64>,
    levels: Option<Vec<norisk_ipc::TrackLevel>>,
) -> Result<std::path::PathBuf, CommandError> {
    if !start_seconds.is_finite() || !end_seconds.is_finite() || end_seconds <= start_seconds {
        return Err(crate::error::AppError::Other(
            "the end of a clip has to come after its start".into(),
        )
        .into());
    }

    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;

    let state = State::get().await?;
    let destination = crate::utils::clip_library::trimmed_destination(&dir, &source)?;
    dispatch(
        &state,
        &destination,
        LauncherToCapture::TrimClip(norisk_ipc::TrimClipRequest {
            source,
            destination: destination.clone(),
            start_seconds,
            end_seconds,
            video_start_seconds,
            video_end_seconds,
            levels: levels.unwrap_or_default(),
        }),
    )
    .await?;

    Ok(destination)
}

async fn clip_dir() -> Result<std::path::PathBuf, CommandError> {
    let state = State::get().await?;
    let config = state.config_manager.get_config().await;
    Ok(config.clips.resolved_output_dir())
}

#[tauri::command]
pub async fn clip_details(
    path: std::path::PathBuf,
) -> Result<Option<crate::utils::clip_library::ClipDetails>, CommandError> {
    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;
    Ok(tokio::task::spawn_blocking(move || {
        crate::utils::clip_library::read_details(&source)
    })
    .await
    .map_err(|e| crate::error::AppError::Other(format!("reading the clip's details failed: {e}")))?)
}

#[tauri::command]
pub async fn clip_save_thumbnail(
    path: std::path::PathBuf,
    jpeg: Vec<u8>,
) -> Result<std::path::PathBuf, CommandError> {
    let dir = clip_dir().await?;
    Ok(tokio::task::spawn_blocking(move || {
        crate::utils::clip_library::write_thumbnail(&dir, &path, &jpeg)
    })
    .await
    .map_err(|e| crate::error::AppError::Other(format!("writing the still failed: {e}")))??)
}

#[tauri::command]
pub fn clip_list_screens() -> Vec<crate::utils::screens::ScreenInfo> {
    crate::utils::screens::list()
}

#[tauri::command]
pub async fn clip_open_apps() -> Result<Vec<crate::utils::game_detect::OpenApp>, CommandError> {
    Ok(tokio::task::spawn_blocking(crate::utils::game_detect::open_apps)
        .await
        .map_err(|e| crate::error::AppError::Other(format!("listing open apps failed: {e}")))?)
}

#[tauri::command]
pub async fn clip_set_favourite(
    path: std::path::PathBuf,
    favourite: bool,
) -> Result<(), CommandError> {
    let dir = clip_dir().await?;
    crate::utils::clip_library::set_favourite(&dir, &path, favourite)?;
    crate::commands::analytics_command::track(
        "clip_favourited",
        serde_json::json!({ "favourite": favourite }),
    );
    Ok(())
}

async fn with_draft<T: Send + 'static>(
    path: std::path::PathBuf,
    work: impl FnOnce(&std::path::Path, &std::path::Path) -> crate::error::Result<T> + Send + 'static,
) -> Result<T, CommandError> {
    let dir = clip_dir().await?;
    Ok(tokio::task::spawn_blocking(move || work(&dir, &path))
        .await
        .map_err(|e| crate::error::AppError::Other(format!("the draft task failed: {e}")))??)
}

#[tauri::command]
pub async fn clip_draft_load(path: std::path::PathBuf) -> Result<Option<serde_json::Value>, CommandError> {
    with_draft(path, crate::utils::clip_library::read_draft).await
}

#[tauri::command]
pub async fn clip_draft_save(path: std::path::PathBuf, draft: serde_json::Value) -> Result<(), CommandError> {
    with_draft(path, move |dir, path| crate::utils::clip_library::write_draft(dir, path, &draft)).await
}

#[tauri::command]
pub async fn clip_draft_forget(path: std::path::PathBuf) -> Result<(), CommandError> {
    with_draft(path, crate::utils::clip_library::forget_draft).await
}

#[tauri::command]
pub async fn clip_media_pick(
    window: tauri::WebviewWindow,
    kind: crate::utils::clip_media::MediaKind,
    filter: String,
) -> Result<Option<crate::utils::clip_media::MediaFile>, CommandError> {
    use tauri_plugin_dialog::DialogExt;

    let (answer, picked) = tokio::sync::oneshot::channel();
    window
        .dialog()
        .file()
        .set_parent(&window)
        .add_filter(filter, kind.extensions())
        .pick_file(move |path| {
            let _ = answer.send(path);
        });
    let Some(picked) = picked.await.ok().flatten() else {
        return Ok(None);
    };
    let source = picked
        .into_path()
        .map_err(|e| crate::error::AppError::Other(format!("that is not a file on this computer: {e}")))?;

    Ok(Some(
        tokio::task::spawn_blocking(move || {
            crate::utils::clip_media::import(&crate::utils::clip_media::media_dir(), &source, kind)
        })
        .await
        .map_err(|e| crate::error::AppError::Other(format!("copying the file failed: {e}")))??,
    ))
}

#[tauri::command]
pub async fn clip_media_sticker(name: String) -> Result<crate::utils::clip_media::MediaFile, CommandError> {
    use crate::utils::clip_media::{media_dir, sticker};
    Ok(tokio::task::spawn_blocking(move || sticker(&media_dir(), &name))
        .await
        .map_err(|e| crate::error::AppError::Other(format!("adding the sticker failed: {e}")))??)
}

#[tauri::command]
pub async fn clip_media_emoji(picture: String) -> Result<String, CommandError> {
    use crate::utils::clip_media::{emoji, media_dir};
    Ok(tokio::task::spawn_blocking(move || emoji(&media_dir(), &picture))
        .await
        .map_err(|e| crate::error::AppError::Other(format!("adding the emoji failed: {e}")))??)
}

#[tauri::command]
pub async fn clip_media_find(
    kind: crate::utils::clip_media::MediaKind,
    file: String,
) -> Option<crate::utils::clip_media::FoundMedia> {
    use crate::utils::clip_media::{found, media_dir};
    found(&media_dir(), &file, kind).ok()
}

#[tauri::command]
pub async fn clip_rename(
    app: tauri::AppHandle,
    path: std::path::PathBuf,
    name: String,
) -> Result<std::path::PathBuf, CommandError> {
    refuse_while_editing(&app, &path)?;
    let dir = clip_dir().await?;
    let renamed = crate::utils::clip_library::rename(&dir, &path, &name)?;
    log::info!("Renamed {} to {}", path.display(), renamed.display());
    crate::commands::analytics_command::track("clip_renamed", serde_json::json!({}));
    Ok(renamed)
}

#[tauri::command]
pub async fn clip_open_folder(app: tauri::AppHandle) -> Result<(), CommandError> {
    use tauri_plugin_opener::OpenerExt;

    let dir = clip_dir().await?;
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| {
            crate::error::AppError::Other(format!(
                "could not create the clip folder {}: {e}",
                dir.display()
            ))
        })?;
    }

    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| crate::error::AppError::Other(format!("could not open the clip folder: {e}")))?;
    Ok(())
}

pub const EDITOR_LABEL: &str = "clip_editor";

#[derive(Serialize, Clone)]
pub struct EditorClip {
    path: String,
    name: String,
}

static EDITOR_CLIP: std::sync::Mutex<Option<EditorClip>> = std::sync::Mutex::new(None);

static EDITOR_OPENING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn open_in_editor(app: &tauri::AppHandle) -> Option<EditorClip> {
    use tauri::Manager;

    app.get_webview_window(EDITOR_LABEL)?;
    EDITOR_CLIP.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn editing_clip(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    open_in_editor(app).map(|clip| std::path::PathBuf::from(clip.path))
}

fn refuse_while_editing(app: &tauri::AppHandle, path: &std::path::Path) -> Result<(), CommandError> {
    let same = |a: &std::path::Path, b: &std::path::Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    if editing_clip(app).is_some_and(|open| same(&open, path)) {
        return Err(crate::error::AppError::Other(
            "This clip is open in the editor. Close the editor first.".into(),
        )
        .into());
    }
    Ok(())
}

#[tauri::command]
pub fn clip_editor_current(app: tauri::AppHandle) -> Option<EditorClip> {
    open_in_editor(&app)
}

#[tauri::command]
pub fn clip_editor_close(window: tauri::WebviewWindow) -> Result<(), CommandError> {
    if window.label() != EDITOR_LABEL {
        return Err(crate::error::AppError::Other("only the clip editor can close itself here".into()).into());
    }
    window
        .destroy()
        .map_err(|e| crate::error::AppError::Other(format!("could not close the clip editor: {e}")))?;
    Ok(())
}

#[tauri::command]
pub async fn clip_open_editor(
    app: tauri::AppHandle,
    path: std::path::PathBuf,
    name: String,
) -> Result<(), CommandError> {
    use tauri::{Emitter, Manager};

    let dir = clip_dir().await?;
    let source = crate::utils::clip_library::resolve_clip(&dir, &path)?;
    let clip = EditorClip {
        path: source.to_string_lossy().into_owned(),
        name,
    };
    let _opening = EDITOR_OPENING.lock().await;
    *EDITOR_CLIP.lock().unwrap_or_else(|e| e.into_inner()) = Some(clip.clone());

    if let Some(window) = app.get_window(EDITOR_LABEL) {
        app.emit_to(EDITOR_LABEL, "clip_editor_open", &clip).map_err(|e| {
            crate::error::AppError::Other(format!("could not hand the clip to the editor: {e}"))
        })?;
        let _ = crate::utils::window_focus::bring_to_front(&window);
        return Ok(());
    }

    let url = "clip-editor-window.html";
    tauri::WebviewWindowBuilder::new(&app, EDITOR_LABEL, tauri::WebviewUrl::App(url.into()))
        .title("Clip Editor")
        .inner_size(1400.0, 860.0)
        .min_inner_size(1024.0, 640.0)
        .decorations(false)
        .center()
        .visible(false)
        .build()
        .map_err(|e| crate::error::AppError::Other(format!("could not open the clip editor: {e}")))?;
    Ok(())
}
