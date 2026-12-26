use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use norisk_ipc::{CaptureState, CaptureToLauncher, LauncherToCapture, ReadyInfo};
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use norisk_ipc::{decode_line, encode_line};
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[cfg(windows)]
use tokio::net::windows::named_pipe::ClientOptions;
use tokio::sync::{mpsc, RwLock};

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
use crate::config::ProjectDirsExt;
use crate::commands::analytics_command::{megabytes, tenths, track};
use crate::error::{AppError, Result};
use serde_json::json;

#[cfg(target_os = "macos")]
const SHUTDOWN_GRACE: Duration = Duration::from_secs(35);
#[cfg(not(target_os = "macos"))]
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

const PING_INTERVAL: Duration = Duration::from_secs(2);

const ENGINE_REPORTS_PROTOCOL: bool = cfg!(not(target_os = "macos"));

const HEARTBEAT_GRACE: Duration = Duration::from_secs(20);

const BACKOFF: &[Duration] = &[
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(15),
];

#[derive(Clone, Default)]
struct Session {
    config: Option<norisk_ipc::CaptureConfig>,
    attached_pid: Option<u32>,
    attached_screen: Option<String>,
    attached_game: Option<String>,
    buffering_enabled: Option<bool>,
    attached_at: Option<std::time::Instant>,
    buffering_since: Option<std::time::Instant>,
}

fn attaching_failed(code: norisk_ipc::ErrorCode) -> bool {
    use norisk_ipc::ErrorCode::{
        EncoderUnavailable, GraphicsDevice, Internal, NotRecording, WindowNotFound,
    };

    matches!(
        code,
        WindowNotFound | EncoderUnavailable | GraphicsDevice | Internal | NotRecording
    )
}

fn gpu_vendor(adapter: &str) -> &'static str {
    let lower = adapter.to_ascii_lowercase();
    if lower.contains("nvidia") || lower.contains("geforce") {
        "nvidia"
    } else if lower.contains("amd") || lower.contains("radeon") {
        "amd"
    } else if lower.contains("intel") {
        "intel"
    } else {
        "other"
    }
}

fn game_kind(game: Option<&str>) -> &'static str {
    match game {
        Some("Minecraft") => "minecraft",
        Some(_) => "other",
        None => "none",
    }
}

fn settings_props(config: Option<&norisk_ipc::CaptureConfig>) -> serde_json::Value {
    match config {
        Some(c) => json!({
            "codec": c.codec,
            "encoder": c.encoder,
            "width": c.width,
            "height": c.height,
            "fps": c.fps,
            "bitrate_kbps": c.bitrate_kbps,
            "buffer_seconds": c.buffer_seconds,
            "capture_audio": c.capture_audio,
            "audio_source": c.audio_source,
            "capture_microphone": c.capture_microphone,
        }),
        None => json!({}),
    }
}

fn merged(mut base: serde_json::Value, extra: serde_json::Value) -> serde_json::Value {
    if let (Some(target), Some(source)) = (base.as_object_mut(), extra.as_object()) {
        target.extend(source.clone());
    }
    base
}

pub type ExportOutcome = std::result::Result<norisk_ipc::ExportedClip, String>;

pub struct ExportWatch {
    pub progress: mpsc::UnboundedReceiver<(u32, u32)>,
    pub done: tokio::sync::oneshot::Receiver<ExportOutcome>,
}

struct WatchedExport {
    progress: mpsc::UnboundedSender<(u32, u32)>,
    done: tokio::sync::oneshot::Sender<ExportOutcome>,
}

pub struct CaptureSupervisor {
    session_id: String,
    commands: mpsc::UnboundedSender<LauncherToCapture>,
    commands_rx: tokio::sync::Mutex<Option<mpsc::UnboundedReceiver<LauncherToCapture>>>,
    session: std::sync::Mutex<Session>,
    state: Arc<RwLock<CaptureState>>,
    ready: Arc<RwLock<Option<ReadyInfo>>>,
    active: Arc<RwLock<Option<(norisk_ipc::ClipCodec, norisk_ipc::EncoderPreference)>>>,
    last_status: Arc<RwLock<Option<norisk_ipc::StatusReport>>>,
    last_error: Arc<RwLock<Option<norisk_ipc::CaptureError>>>,
    app: Arc<RwLock<Option<tauri::AppHandle>>>,
    running: Arc<RwLock<bool>>,
    starting: tokio::sync::Mutex<()>,
    incompatible: std::sync::atomic::AtomicBool,
    watched: std::sync::Mutex<HashMap<PathBuf, WatchedExport>>,
}

impl CaptureSupervisor {
    pub fn new() -> Self {
        let (commands, commands_rx) = mpsc::unbounded_channel();
        Self {
            session_id: uuid::Uuid::new_v4().to_string(),
            commands,
            commands_rx: tokio::sync::Mutex::new(Some(commands_rx)),
            session: std::sync::Mutex::new(Session::default()),
            state: Arc::new(RwLock::new(CaptureState::Idle)),
            ready: Arc::new(RwLock::new(None)),
            active: Arc::new(RwLock::new(None)),
            last_status: Arc::new(RwLock::new(None)),
            last_error: Arc::new(RwLock::new(None)),
            app: Arc::new(RwLock::new(None)),
            running: Arc::new(RwLock::new(false)),
            starting: tokio::sync::Mutex::new(()),
            incompatible: std::sync::atomic::AtomicBool::new(false),
            watched: std::sync::Mutex::new(HashMap::new()),
        }
    }

    pub fn watch_export(&self, destination: PathBuf) -> ExportWatch {
        let (progress, progress_rx) = mpsc::unbounded_channel();
        let (done, done_rx) = tokio::sync::oneshot::channel();
        self.watched_exports()
            .insert(destination, WatchedExport { progress, done });
        ExportWatch {
            progress: progress_rx,
            done: done_rx,
        }
    }

    pub fn unwatch_export(&self, destination: &Path) {
        self.watched_exports().remove(destination);
    }

    fn watched_exports(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, WatchedExport>> {
        self.watched.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn claim_export(&self, event: CaptureToLauncher) -> Option<CaptureToLauncher> {
        let mut watched = self.watched_exports();
        match &event {
            CaptureToLauncher::ExportProgress(progress) => {
                if let Some(watcher) = progress.destination.as_ref().and_then(|d| watched.get(d)) {
                    let _ = watcher.progress.send((progress.done, progress.total));
                    return None;
                }
            }
            CaptureToLauncher::ClipExported(exported) => {
                if let Some(watcher) = watched.remove(&exported.path) {
                    let _ = watcher.done.send(Ok(exported.clone()));
                    return None;
                }
            }
            CaptureToLauncher::ExportCancelled(cancelled) => {
                if let Some(watcher) = watched.remove(&cancelled.destination) {
                    let _ = watcher.done.send(Err("the export was cancelled".into()));
                    return None;
                }
            }
            CaptureToLauncher::Error(error) => {
                if let Some(watcher) = error.destination.as_ref().and_then(|d| watched.remove(d)) {
                    log::warn!("A watched export failed: {}", error.message);
                    let _ = watcher.done.send(Err(error.message.clone()));
                    return None;
                }
            }
            _ => {}
        }
        drop(watched);
        Some(event)
    }

    pub async fn state(&self) -> CaptureState {
        *self.state.read().await
    }

    pub async fn ready_info(&self) -> Option<ReadyInfo> {
        self.ready.read().await.clone()
    }

    pub async fn attach_app(&self, app: tauri::AppHandle) {
        *self.app.write().await = Some(app);
    }

    pub async fn active_encoder(
        &self,
    ) -> Option<(norisk_ipc::ClipCodec, norisk_ipc::EncoderPreference)> {
        *self.active.read().await
    }

    pub async fn last_status(&self) -> Option<norisk_ipc::StatusReport> {
        self.last_status.read().await.clone()
    }

    pub async fn last_error(&self) -> Option<norisk_ipc::CaptureError> {
        self.last_error.read().await.clone()
    }

    pub async fn is_running(&self) -> bool {
        *self.running.read().await
    }

    pub async fn is_listening(&self) -> bool {
        self.is_running().await && self.ready.read().await.is_some()
    }

    pub async fn report_not_listening(&self) {
        let error = norisk_ipc::CaptureError {
            code: norisk_ipc::ErrorCode::NotRecording,
            message: "the capture engine is not running".into(),
            recoverable: true,
            source: None,
            destination: None,
        };
        if let Some(app) = self.app.read().await.as_ref() {
            use tauri::Emitter;
            let _ = app.emit("clip_error", &error);
        }
    }

    pub fn send(&self, command: LauncherToCapture) -> Result<()> {
        if self.incompatible.load(std::sync::atomic::Ordering::Acquire) {
            return Err(AppError::Other(
                "the capture engine does not match this launcher; update or reinstall the launcher"
                    .into(),
            ));
        }
        {
            let mut session = self
                .session
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            match &command {
                LauncherToCapture::Configure(config) => session.config = Some(config.clone()),
                LauncherToCapture::AttachWindow { pid } => {
                    session.attached_pid = Some(*pid);
                    session.attached_screen = None;
                }
                LauncherToCapture::AttachScreen { device } => {
                    session.attached_screen = Some(device.clone());
                    session.attached_pid = None;
                }
                LauncherToCapture::DetachWindow => {
                    session.attached_pid = None;
                    session.attached_screen = None;
                    session.attached_game = None;
                }
                LauncherToCapture::SetBufferEnabled { enabled } => {
                    session.buffering_enabled = Some(*enabled)
                }
                _ => {}
            }
        }

        self.commands
            .send(command)
            .map_err(|_| AppError::Other("the capture supervisor is not running".into()))
    }

    pub fn buffering_wanted(&self) -> bool {
        self.session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .buffering_enabled
            .unwrap_or(true)
    }

    pub fn attached(&self) -> Option<u32> {
        self.session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .attached_pid
    }

    pub fn attached_screen(&self) -> Option<String> {
        self.session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .attached_screen
            .clone()
    }

    pub fn attached_game(&self) -> Option<String> {
        self.session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .attached_game
            .clone()
    }

    fn forget_attachment(&self) {
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        session.attached_pid = None;
        session.attached_screen = None;
        session.attached_game = None;
        session.attached_at = None;
    }

    pub fn attach_screen(&self, device: String, name: String) -> Result<()> {
        self.send(LauncherToCapture::AttachScreen { device })?;
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        session.attached_game = Some(name);
        session.attached_at = Some(std::time::Instant::now());
        Ok(())
    }

    pub fn attach_game(&self, pid: u32, name: String) -> Result<()> {
        self.send(LauncherToCapture::AttachWindow { pid })?;
        let mut session = self
            .session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        session.attached_game = Some(name);
        session.attached_at = Some(std::time::Instant::now());
        Ok(())
    }

    fn track_state_change(
        &self,
        from: CaptureState,
        to: CaptureState,
        status: &norisk_ipc::StatusReport,
    ) {
        use CaptureState::{Attaching, BlockedFullscreenExclusive, Buffering, Failed, Idle, Paused};

        let mut session = self
            .session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let kind = game_kind(session.attached_game.as_deref());
        let method = status.capture_method;

        if to == Buffering && session.buffering_since.is_none() {
            session.buffering_since = Some(std::time::Instant::now());
            if let Some(started) = session.attached_at.take() {
                track(
                    "clip_capture_attached",
                    json!({
                        "game": kind,
                        "capture_method": method,
                        "codec": status.active_codec,
                        "encoder": status.active_encoder,
                        "attach_ms": started.elapsed().as_millis() as u64,
                    }),
                );
            }
        }

        let was_live = matches!(from, Buffering | Paused | BlockedFullscreenExclusive);
        let now_off = matches!(to, Idle | Failed | Attaching);
        if was_live && now_off {
            if let Some(since) = session.buffering_since.take() {
                track(
                    "clip_capture_session",
                    json!({
                        "game": kind,
                        "capture_method": method,
                        "encoder": status.active_encoder,
                        "minutes": tenths(since.elapsed().as_secs_f64() / 60.0),
                        "dropped_frames": status.dropped_frames,
                        "dropped_before_keyframe": status.dropped_before_keyframe,
                        "encode_latency_ms_p99": status.encode_latency_ms_p99,
                        "ended_with": format!("{to:?}"),
                    }),
                );
            }
        }
    }

    pub fn detach(&self) -> Result<()> {
        self.send(LauncherToCapture::DetachWindow)
    }

    fn session_snapshot(&self) -> Session {
        self.session
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    pub async fn start(self: &Arc<Self>, exe: PathBuf) -> Result<()> {
        #[cfg(target_os = "macos")]
        if !norisk_capture::macos::capture_supported() {
            return Err(AppError::Other("Clips require macOS 15 or newer.".into()));
        }
        let _one_start_at_a_time = self.starting.lock().await;
        if *self.running.read().await {
            return Ok(());
        }

        let mut receiver = self.take_command_receiver().await?;
        self.incompatible.store(false, std::sync::atomic::Ordering::Release);

        let mut stale = 0;
        while receiver.try_recv().is_ok() {
            stale += 1;
        }
        if stale > 0 {
            log::debug!("Dropped {stale} command(s) left over from the last capture engine");
        }

        *self.running.write().await = true;

        let supervisor = Arc::clone(self);
        tokio::spawn(async move {
            let receiver = supervisor.supervise(exe, receiver).await;
            *supervisor.running.write().await = false;
            *supervisor.state.write().await = CaptureState::Idle;
            *supervisor.commands_rx.lock().await = Some(receiver);
        });

        Ok(())
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    async fn take_command_receiver(
        &self,
    ) -> Result<mpsc::UnboundedReceiver<LauncherToCapture>> {
        const HANDOVER_TIMEOUT: Duration = SHUTDOWN_GRACE.saturating_add(Duration::from_secs(1));
        const POLL: Duration = Duration::from_millis(50);

        let deadline = tokio::time::Instant::now() + HANDOVER_TIMEOUT;
        loop {
            if let Some(receiver) = self.commands_rx.lock().await.take() {
                return Ok(receiver);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(AppError::Other(
                    "the previous capture engine has not finished shutting down".into(),
                ));
            }
            tokio::time::sleep(POLL).await;
        }
    }

    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    pub async fn start(self: &Arc<Self>, _exe: PathBuf) -> Result<()> {
        log::debug!("Capture engine is unavailable on this platform");
        Ok(())
    }

    pub async fn stop(&self) {
        let mut running = self.running.write().await;
        if *running {
            let _ = self.commands.send(LauncherToCapture::Shutdown);
        }
        *running = false;
    }

    #[cfg(target_os = "macos")]
    pub async fn finish_shutdown(&self) {
        self.stop().await;
        let deadline = tokio::time::Instant::now() + SHUTDOWN_GRACE + Duration::from_secs(1);
        while self.commands_rx.lock().await.is_none() && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    async fn supervise(
        &self,
        exe: PathBuf,
        mut commands: mpsc::UnboundedReceiver<LauncherToCapture>,
    ) -> mpsc::UnboundedReceiver<LauncherToCapture> {
        let mut attempt = 0usize;

        loop {
            let outcome = self.run_once(&exe, &mut commands).await;
            crate::utils::clip_library::release_all_destinations();
            for (_, watcher) in self.watched_exports().drain() {
                let _ = watcher.done.send(Err("the capture engine stopped".into()));
            }
            if let Some(app) = self.app.read().await.as_ref() {
                use tauri::Emitter;
                let _ = app.emit("clip_engine_stopped", ());
            }
            match outcome {
                Outcome::Shutdown => {
                    log::info!("Capture engine shut down as requested");
                    return commands;
                }
                Outcome::Incompatible => {
                    log::error!("Capture engine does not match this launcher; not restarting it");
                    *self.ready.write().await = None;
                    *self.active.write().await = None;
                    *self.last_status.write().await = None;
                    *self.state.write().await = CaptureState::Failed;
                    return commands;
                }
                Outcome::Lost(reason) => {
                    log::warn!("Capture engine went away: {reason}");
                    *self.state.write().await = CaptureState::Attaching;
                    *self.ready.write().await = None;
                    *self.active.write().await = None;
                    *self.last_status.write().await = None;
                }
            }

            let Some(delay) = BACKOFF.get(attempt) else {
                log::error!(
                    "Capture engine failed {} times; giving up until it is started again",
                    BACKOFF.len()
                );
                *self.state.write().await = CaptureState::Failed;
                return commands;
            };
            attempt += 1;

            log::info!("Restarting the capture engine in {:.0}s", delay.as_secs_f32());
            *self.state.write().await = CaptureState::Attaching;
            let wake = tokio::time::Instant::now() + *delay;
            while tokio::time::Instant::now() < wake {
                if !*self.running.read().await {
                    log::info!("Capture engine stopped while waiting to restart it");
                    return commands;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }

    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    async fn run_once(
        &self,
        exe: &PathBuf,
        commands: &mut mpsc::UnboundedReceiver<LauncherToCapture>,
    ) -> Outcome {
        #[cfg(windows)]
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let pipe_name = norisk_ipc::pipe_name(&self.session_id);
        let log_dir = crate::config::LAUNCHER_DIRECTORY
            .root_dir()
            .join("logs");

        let mut command = tokio::process::Command::new(exe);
        command
            .arg("--pipe")
            .arg(&pipe_name)
            .arg("--log-dir")
            .arg(&log_dir)
            .arg("--parent-pid")
            .arg(std::process::id().to_string())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        #[cfg(unix)]
        command.stdin(std::process::Stdio::piped());
        #[cfg(target_os = "linux")]
        crate::utils::appimage_env::restore_host_tokio(&mut command);

        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => return Outcome::Lost(format!("could not start {}: {e}", exe.display())),
        };
        log::info!("Capture engine started (pid {:?})", child.id());

        #[cfg(windows)]
        if let Some(out) = child.stdout.take() {
            forward_engine_output(out);
        }
        if let Some(err) = child.stderr.take() {
            forward_engine_output(err);
        }

        #[cfg(windows)]
        let client = match connect_with_retry(&pipe_name).await {
            Ok(client) => client,
            Err(e) => {
                let _ = child.kill().await;
                return Outcome::Lost(format!("could not connect to {pipe_name}: {e}"));
            }
        };

        #[cfg(windows)]
        let (reader, mut writer) = tokio::io::split(client);
        #[cfg(unix)]
        let (reader, mut writer) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let mut lines = BufReader::new(reader).lines();
        let mut shutdown_deadline: Option<tokio::time::Instant> = None;

        let session = self.session_snapshot();
        let mut replay: Vec<LauncherToCapture> = Vec::new();
        if let Some(config) = session.config {
            replay.push(LauncherToCapture::Configure(config));
        }
        if let Some(enabled) = session.buffering_enabled {
            replay.push(LauncherToCapture::SetBufferEnabled { enabled });
        }
        if let Some(pid) = session.attached_pid {
            replay.push(LauncherToCapture::AttachWindow { pid });
        }
        if let Some(device) = session.attached_screen {
            replay.push(LauncherToCapture::AttachScreen { device });
        }
        if !replay.is_empty() {
            log::info!("Restoring {} session command(s) on the capture engine", replay.len());
            for command in replay {
                let Ok(line) = encode_line(&command) else {
                    continue;
                };
                if writer.write_all(line.as_bytes()).await.is_err() {
                    let _ = child.kill().await;
                    return Outcome::Lost("session restore failed".into());
                }
            }
            let _ = writer.flush().await;
        }

        let mut ping = tokio::time::interval(PING_INTERVAL);
        let mut sequence = 0u64;
        let mut last_pong = Instant::now();

        loop {
            tokio::select! {
                line = lines.next_line() => match line {
                    Ok(Some(line)) if line.trim().is_empty() => {}
                    Ok(Some(line)) => match decode_line::<CaptureToLauncher>(&line) {
                        Ok(event) => {
                            if matches!(event, CaptureToLauncher::Pong { .. }) {
                                last_pong = Instant::now();
                            }
                            self.absorb(event).await;
                            if self.incompatible.load(std::sync::atomic::Ordering::Acquire) {
                                let _ = child.kill().await;
                                return Outcome::Incompatible;
                            }
                        }
                        Err(e) => log::warn!("Undecodable message from the capture engine: {e}"),
                    },
                    Ok(None) => {
                        if let Some(deadline) = shutdown_deadline {
                            let _ = tokio::time::timeout_at(deadline, child.wait()).await;
                            let _ = child.kill().await;
                            return Outcome::Shutdown;
                        }
                        let _ = child.kill().await;
                        return Outcome::Lost("the engine closed the pipe".into());
                    }
                    Err(e) => {
                        let _ = child.kill().await;
                        return Outcome::Lost(format!("read failed: {e}"));
                    }
                },

                command = commands.recv() => {
                    let Some(command) = command else {
                        let _ = child.kill().await;
                        return Outcome::Shutdown;
                    };
                    let shutdown = matches!(command, LauncherToCapture::Shutdown);
                    if let Ok(line) = encode_line(&command) {
                        if writer.write_all(line.as_bytes()).await.is_err() {
                            let _ = child.kill().await;
                            return Outcome::Lost("write failed".into());
                        }
                        let _ = writer.flush().await;
                    }
                    if shutdown {
                        shutdown_deadline = Some(tokio::time::Instant::now() + SHUTDOWN_GRACE);
                    }
                }

                _ = tokio::time::sleep_until(shutdown_deadline.unwrap_or_else(tokio::time::Instant::now)), if shutdown_deadline.is_some() => {
                    log::warn!("Capture engine did not finish shutting down in time");
                    let _ = child.kill().await;
                    return Outcome::Shutdown;
                }

                _ = ping.tick(), if shutdown_deadline.is_none() => {
                    let silent_for = last_pong.elapsed();
                    if silent_for >= HEARTBEAT_GRACE {
                        let _ = child.kill().await;
                        return Outcome::Lost(format!(
                            "no heartbeat answer for {silent_for:?}"
                        ));
                    }
                    sequence += 1;
                    if let Ok(line) = encode_line(&LauncherToCapture::Ping { seq: sequence }) {
                        if writer.write_all(line.as_bytes()).await.is_err() {
                            let _ = child.kill().await;
                            return Outcome::Lost("heartbeat write failed".into());
                        }
                        let _ = writer.flush().await;
                    }
                }

                status = child.wait(), if shutdown_deadline.is_none() => {
                    return Outcome::Lost(match status {
                        Ok(status) => format!("process exited with {status}"),
                        Err(e) => format!("could not wait on the process: {e}"),
                    });
                }
            }
        }
    }

    async fn absorb(&self, event: CaptureToLauncher) {
        let Some(event) = self.claim_export(event) else {
            return;
        };
        match event {
            CaptureToLauncher::Ready(info) => {
                if ENGINE_REPORTS_PROTOCOL && info.protocol_version != norisk_ipc::PROTOCOL_VERSION {
                    self.incompatible.store(true, std::sync::atomic::Ordering::Release);
                    log::error!(
                        "Capture engine speaks protocol {} but this launcher speaks {}",
                        info.protocol_version,
                        norisk_ipc::PROTOCOL_VERSION
                    );
                    Box::pin(self.absorb(CaptureToLauncher::Error(norisk_ipc::CaptureError {
                        code: norisk_ipc::ErrorCode::Protocol,
                        message: format!(
                            "The capture engine speaks protocol {} but the launcher speaks {}. \
                             Update or reinstall the launcher so both halves are the same version.",
                            info.protocol_version,
                            norisk_ipc::PROTOCOL_VERSION
                        ),
                        recoverable: false,
                        source: None,
                        destination: None,
                    })))
                    .await;
                    return;
                }
                {
                    let mut last_error = self.last_error.write().await;
                    if last_error.as_ref().is_some_and(|e| e.code == norisk_ipc::ErrorCode::Protocol) {
                        *last_error = None;
                    }
                }
                log::info!(
                    "Capture engine {} ready on {} with {:?}",
                    info.engine_version,
                    info.adapter,
                    info.available_encoders
                );

                let config = self.session_snapshot().config;
                track(
                    "clip_engine_ready",
                    merged(
                        json!({
                            "engine_version": info.engine_version,
                            "gpu_vendor": gpu_vendor(&info.adapter),
                            "driver_too_old": info.capabilities.iter().any(|c| c.driver_too_old),
                            "encoders": info.available_encoders,
                            "hardware_encoders": info
                                .capabilities
                                .iter()
                                .filter(|c| c.available && c.hardware)
                                .count(),
                            "game_only_audio": info.supports_game_only_audio,
                        }),
                        settings_props(config.as_ref()),
                    ),
                );

                *self.ready.write().await = Some(info);
            }
            CaptureToLauncher::Status(status) => {
                if status.state == CaptureState::Buffering {
                    let mut last_error = self.last_error.write().await;
                    if last_error.as_ref().is_some_and(|e| e.code != norisk_ipc::ErrorCode::Protocol) {
                        *last_error = None;
                    }
                }
                {
                    let mut current = self.state.write().await;
                    if *current != status.state {
                        log::debug!("Capture state: {:?} -> {:?}", *current, status.state);
                        self.track_state_change(*current, status.state, &status);
                        *current = status.state;
                    }
                }

                *self.active.write().await = match (status.active_codec, status.active_encoder) {
                    (Some(codec), Some(encoder)) => Some((codec, encoder)),
                    _ => None,
                };
                *self.last_status.write().await = Some(status);
            }
            CaptureToLauncher::ClipSaved(mut manifest) => {
                log::info!(
                    "Clip saved: {} ({:.1}s, {:.1} MB)",
                    manifest.path.display(),
                    manifest.duration_seconds,
                    manifest.size_bytes as f64 / 1e6
                );

                {
                    let status = self.last_status.read().await.clone();
                    let active = *self.active.read().await;
                    track(
                        "clip_saved",
                        json!({
                            "game": game_kind(self.attached_game().as_deref()),
                            "reason": manifest.reason,
                            "duration_s": tenths(manifest.duration_seconds as f64),
                            "size_mb": megabytes(manifest.size_bytes),
                            "width": manifest.width,
                            "height": manifest.height,
                            "fps": manifest.fps,
                            "bitrate_kbps": manifest.bitrate_kbps,
                            "audio_tracks": manifest.audio_tracks.len(),
                            "codec": active.map(|(codec, _)| codec),
                            "encoder": active.map(|(_, encoder)| encoder),
                            "capture_method": status.as_ref().and_then(|s| s.capture_method),
                            "capture_fps": status.as_ref().map(|s| s.capture_fps.round()),
                            "encode_fps": status.as_ref().map(|s| s.encode_fps.round()),
                            "dropped_frames": status.as_ref().map(|s| s.dropped_frames),
                            "encode_latency_ms_p99": status.as_ref().map(|s| s.encode_latency_ms_p99),
                            "buffer_fill_s": status.as_ref().map(|s| s.buffer_fill_seconds.round()),
                        }),
                    );
                }

                {
                    let mut details = crate::utils::clip_library::ClipDetails::from(&manifest);
                    details.game = self.attached_game();
                    let pid = self.attached();
                    let path = manifest.path.clone();
                    details.markers = crate::utils::clip_markers::of_clip(pid, &manifest).await;
                    if let Err(e) = tokio::task::spawn_blocking(move || {
                        details.server = pid.and_then(crate::utils::game_sessions::server_of);
                        crate::utils::clip_library::write_details(&path, &details)
                    })
                    .await
                    .map_err(|e| format!("{e}"))
                    .and_then(|inner| inner.map_err(|e| format!("{e}")))
                    {
                        log::warn!("Could not describe the saved clip: {e}");
                    }
                }

                if let Some(still) = manifest.thumbnail.take() {
                    manifest.thumbnail = adopt_engine_thumbnail(still, &manifest.path).await;
                }

                if let Some(dir) = self.clip_dir_for_cleanup().await {
                    let (dir, limit) = dir;
                    let mut keep = vec![manifest.path.clone()];
                    keep.extend(
                        self.app
                            .read()
                            .await
                            .as_ref()
                            .and_then(crate::commands::clip_commands::editing_clip),
                    );
                    tokio::spawn(async move {
                        static CLEANUP: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
                        let _one_at_a_time = CLEANUP.lock().await;
                        match tokio::task::spawn_blocking(move || {
                            crate::utils::clip_library::enforce_limit(&dir, limit, &keep)
                        })
                        .await
                        {
                            Ok(Ok(removed)) if !removed.is_empty() => {
                                log::info!("Storage limit: removed {} old clip(s)", removed.len());
                            }
                            Ok(Ok(_)) => {}
                            Ok(Err(e)) => log::warn!("Could not enforce the storage limit: {e}"),
                            Err(e) => log::warn!("Storage cleanup task failed: {e}"),
                        }
                    });
                }

                match self.app.read().await.as_ref() {
                    Some(app) => {
                        use tauri::Emitter;
                        match app.emit("clip_saved", &manifest) {
                            Ok(()) => log::debug!("Told the UI about the saved clip"),
                            Err(e) => {
                                log::warn!("Could not tell the UI about the saved clip: {e}")
                            }
                        }
                    }
                    None => log::warn!("No UI handle; the saved clip cannot be confirmed on screen"),
                }
            }
            CaptureToLauncher::AudioPreviewReady(preview) => {
                log::debug!(
                    "Audio preview ready for {}: {} track(s)",
                    preview.source.display(),
                    preview.tracks.len()
                );
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_audio_preview", &preview) {
                        log::warn!("Could not hand the audio preview to the UI: {e}");
                    }
                }
            }
            CaptureToLauncher::ExportProgress(progress) => {
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    let _ = app.emit("clip_export_progress", &progress);
                }
            }
            CaptureToLauncher::ExportCancelled(cancelled) => {
                log::info!("Cancelled writing {}", cancelled.destination.display());
                crate::utils::clip_library::release_destination(&cancelled.destination);
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_export_cancelled", &cancelled) {
                        log::warn!("Could not tell the UI about the cancelled export: {e}");
                    }
                }
            }
            CaptureToLauncher::ClipExported(exported) => {
                log::info!(
                    "Vertical clip written: {} ({}x{}, {:.1} MB)",
                    exported.path.display(),
                    exported.width,
                    exported.height,
                    exported.size_bytes as f64 / 1e6
                );
                track(
                    "clip_exported_vertical",
                    json!({
                        "duration_s": tenths(exported.duration_seconds),
                        "size_mb": megabytes(exported.size_bytes),
                        "width": exported.width,
                        "height": exported.height,
                    }),
                );
                {
                    let exported = exported.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        let details = crate::utils::clip_library::describe_export(&exported);
                        if let Err(e) = crate::utils::clip_library::write_details(&exported.path, &details) {
                            log::warn!("Could not describe the exported clip: {e}");
                        }
                    })
                    .await;
                }

                crate::utils::clip_library::release_destination(&exported.path);
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_exported", &exported) {
                        log::warn!("Could not tell the UI about the export: {e}");
                    }
                }
            }
            CaptureToLauncher::GifExported(exported) => {
                log::info!(
                    "GIF written: {} ({}x{}, {} frames, {:.1} MB)",
                    exported.path.display(),
                    exported.width,
                    exported.height,
                    exported.frames,
                    exported.size_bytes as f64 / 1e6
                );
                track(
                    "clip_exported_gif",
                    json!({
                        "duration_s": tenths(exported.duration_seconds),
                        "size_mb": megabytes(exported.size_bytes),
                        "width": exported.width,
                        "height": exported.height,
                        "frames": exported.frames,
                        "truncated": exported.truncated,
                    }),
                );
                crate::utils::clip_library::release_destination(&exported.path);
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_gif_exported", &exported) {
                        log::warn!("Could not tell the UI about the GIF: {e}");
                    }
                }
            }
            CaptureToLauncher::ClipTrimmed(trimmed) => {
                log::info!(
                    "Trimmed clip written: {} ({:.1}s, {:.1} MB)",
                    trimmed.path.display(),
                    trimmed.duration_seconds,
                    trimmed.size_bytes as f64 / 1e6
                );
                track(
                    "clip_trimmed",
                    json!({
                        "duration_s": tenths(trimmed.duration_seconds),
                        "start_s": tenths(trimmed.start_seconds),
                        "size_mb": megabytes(trimmed.size_bytes),
                    }),
                );

                {
                    let source = trimmed.source.clone();
                    let path = trimmed.path.clone();
                    let (start, end) = (trimmed.start_seconds, trimmed.end_seconds);
                    let _ = tokio::task::spawn_blocking(move || {
                        let Some(details) = crate::utils::clip_library::read_details(&source) else {
                            return;
                        };
                        let cut = details.sliced(start, end);
                        if let Err(e) = crate::utils::clip_library::write_details(&path, &cut) {
                            log::warn!("Could not describe the trimmed clip: {e}");
                        }
                    })
                    .await;
                }

                crate::utils::clip_library::release_destination(&trimmed.path);
                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_trimmed", &trimmed) {
                        log::warn!("Could not tell the UI about the trimmed clip: {e}");
                    }
                }
            }
            CaptureToLauncher::Error(error) => {
                if !matches!(
                    error.code,
                    norisk_ipc::ErrorCode::AudioDevice | norisk_ipc::ErrorCode::ClipTooLarge
                ) {
                    *self.last_error.write().await = Some(error.clone());
                }
                log::error!(
                    "Capture engine error [{:?}]: {} (recoverable: {})",
                    error.code,
                    error.message,
                    error.recoverable
                );
                track(
                    "clip_engine_error",
                    json!({
                        "code": error.code,
                        "recoverable": error.recoverable,
                        "game": game_kind(self.attached_game().as_deref()),
                        "capture_method": self.last_status.read().await.as_ref().and_then(|s| s.capture_method),
                    }),
                );
                if attaching_failed(error.code) {
                    self.forget_attachment();
                }
                if let Some(destination) = error.destination.as_ref() {
                    crate::utils::clip_library::release_destination(destination);
                }
                if !error.recoverable {
                    *self.state.write().await = CaptureState::Failed;
                }

                if let Some(app) = self.app.read().await.as_ref() {
                    use tauri::Emitter;
                    if let Err(e) = app.emit("clip_error", &error) {
                        log::warn!("Could not tell the UI about the capture error: {e}");
                    }
                }
            }
            CaptureToLauncher::Pong { .. } => {}
        }
    }
}

impl Default for CaptureSupervisor {
    fn default() -> Self {
        Self::new()
    }
}

async fn adopt_engine_thumbnail(still: PathBuf, clip: &Path) -> Option<PathBuf> {
    let temp = std::env::temp_dir();
    if !still.starts_with(&temp) || still.extension().and_then(|e| e.to_str()) != Some("jpg") {
        log::warn!("Ignoring a thumbnail outside the temporary folder: {}", still.display());
        return None;
    }
    let dir = crate::state::State::get()
        .await
        .ok()?
        .config_manager
        .get_config()
        .await
        .clips
        .resolved_output_dir();
    let clip = clip.to_path_buf();
    let stored = tokio::task::spawn_blocking(move || {
        let jpeg = std::fs::read(&still).map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&still);
        crate::utils::clip_library::write_thumbnail(&dir, &clip, &jpeg?).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|inner| inner);
    match stored {
        Ok(path) => Some(path),
        Err(error) => {
            log::warn!("Could not keep the thumbnail the engine made: {error}");
            None
        }
    }
}

enum Outcome {
    Shutdown,
    Incompatible,
    Lost(String),
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn forward_engine_output<R>(reader: R)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let line = line.trim_end();
            if !line.is_empty() {
                log::debug!("Capture engine: {line}");
            }
        }
    });
}

#[cfg(windows)]
async fn connect_with_retry(
    pipe_name: &str,
) -> std::result::Result<tokio::net::windows::named_pipe::NamedPipeClient, std::io::Error> {
    const ATTEMPTS: u32 = 50;
    let mut last = None;

    for _ in 0..ATTEMPTS {
        match ClientOptions::new().open(pipe_name) {
            Ok(client) => return Ok(client),
            Err(e) => {
                last = Some(e);
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }

    Err(last.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::TimedOut, "pipe never became available")
    }))
}

impl CaptureSupervisor {
    async fn clip_dir_for_cleanup(&self) -> Option<(std::path::PathBuf, u32)> {
        let state = crate::state::State::get().await.ok()?;
        let config = state.config_manager.get_config().await;
        let clips = &config.clips;
        if clips.max_storage_gb == 0 {
            return None;
        }
        Some((clips.resolved_output_dir(), clips.max_storage_gb))
    }
}



