pub mod app_audio;
pub mod audio;
pub mod devices;
pub mod encoder;
mod pipeline;
mod screencast;
pub mod x11grab;
mod still;

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use norisk_ipc::{
    decode_line, encode_line, select_encoder, CaptureConfig, CaptureError, CaptureState,
    CaptureToLauncher, ClipManifest, EncoderCapability, EncoderPreference, ErrorCode, LauncherToCapture,
    ReadyInfo, SaveClipRequest, StatusReport, PROTOCOL_VERSION,
};

use crate::writer::{part_path, reserve_path, write_mp4, TrackInfo};
use encoder::EncoderSettings;
pub use encoder::TIME_BASE_DEN;
use pipeline::{Pipeline, Target};
use screencast::Kind;

const STATUS_EVERY: Duration = Duration::from_secs(1);

pub fn run() {
    if std::env::var_os("SVT_LOG").is_none() {
        std::env::set_var("SVT_LOG", "1");
    }
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| args.iter().position(|arg| arg == flag).and_then(|i| args.get(i + 1)).cloned();
    if let Some(dir) = value("--log-dir") {
        let setup = norisk_logging::LogSetup::new(PathBuf::from(dir), "capture.log")
            .level(log::LevelFilter::Debug)
            .console(false);
        if let Err(error) = norisk_logging::init(setup) {
            eprintln!("Could not set up capture logging: {error}");
        }
    }
    std::panic::set_hook(Box::new(|info| {
        let trace = std::backtrace::Backtrace::force_capture();
        log::error!("The capture engine crashed: {info}\n{trace}");
        log::logger().flush();
    }));
    if let Some(parent) = value("--parent-pid").and_then(|pid| pid.parse::<i32>().ok()) {
        die_with_parent(parent);
    }
    unsafe { ffmpeg_next::ffi::av_log_set_level(ffmpeg_next::ffi::AV_LOG_ERROR) };
    log::info!("norisk-capture {} starting on Linux", env!("CARGO_PKG_VERSION"));
    let orphans = norisk_frameshm::remove_orphans(norisk_ipc::frame_shm_name);
    if orphans > 0 {
        log::info!("Removed {orphans} frame buffers left behind by games that are gone");
    }

    let (commands_tx, commands_rx) = mpsc::channel();
    let (events_tx, events_rx) = mpsc::channel::<CaptureToLauncher>();

    std::thread::Builder::new()
        .name("nrc-stdin".into())
        .spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                match decode_line::<LauncherToCapture>(&line) {
                    Ok(command) => {
                        if commands_tx.send(command).is_err() {
                            return;
                        }
                    }
                    Err(error) => log::warn!("Ignoring a command that does not parse: {error}"),
                }
            }
            let _ = commands_tx.send(LauncherToCapture::Shutdown);
        })
        .expect("stdin reader thread");

    let writer = std::thread::Builder::new()
        .name("nrc-stdout".into())
        .spawn(move || {
            let mut stdout = std::io::stdout().lock();
            for event in events_rx {
                let Ok(line) = encode_line(&event) else { continue };
                if stdout.write_all(line.as_bytes()).and_then(|_| stdout.flush()).is_err() {
                    break;
                }
            }
        })
        .expect("stdout writer thread");

    Engine::new(events_tx).run(commands_rx);
    let _ = writer.join();
    log::info!("norisk-capture exiting cleanly");
    log::logger().flush();
}

fn die_with_parent(parent: i32) {
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
        if libc::getppid() != parent {
            log::warn!("The launcher is already gone");
            std::process::exit(0);
        }
    }
}

struct Engine {
    events: Sender<CaptureToLauncher>,
    capabilities: Vec<EncoderCapability>,
    config: Option<CaptureConfig>,
    buffering: bool,
    attached: Option<Target>,
    pipeline: Option<Pipeline>,
    reported_failure: bool,
    last_counts: (u64, u64, Instant),
    saves: Vec<std::thread::JoinHandle<()>>,
}

impl Engine {
    fn new(events: Sender<CaptureToLauncher>) -> Self {
        Self {
            events,
            capabilities: Vec::new(),
            config: None,
            buffering: true,
            attached: None,
            pipeline: None,
            reported_failure: false,
            last_counts: (0, 0, Instant::now()),
            saves: Vec::new(),
        }
    }

    fn emitter(&self) -> crate::edits::Emit {
        let events = std::sync::Mutex::new(self.events.clone());
        std::sync::Arc::new(move |event| {
            let _ = events.lock().unwrap_or_else(|e| e.into_inner()).send(event);
        })
    }

    fn emit(&self, event: CaptureToLauncher) {
        let _ = self.events.send(event);
    }

    fn emit_error(&self, code: ErrorCode, message: String, recoverable: bool) {
        log::warn!("{code:?}: {message}");
        self.emit(CaptureToLauncher::Error(CaptureError { code, message, recoverable, source: None, destination: None }));
    }

    fn run(mut self, commands: mpsc::Receiver<LauncherToCapture>) {
        self.capabilities = encoder::probe();
        let mut available: Vec<EncoderPreference> = Vec::new();
        for capability in self.capabilities.iter().filter(|c| c.available) {
            if !available.contains(&capability.encoder) {
                available.push(capability.encoder);
            }
        }
        log::info!("Usable encoders: {available:?}");
        let (audio_devices, microphones) = match devices::list() {
            Ok(found) => {
                log::info!("Found {} audio outputs and {} microphones", found.outputs.len(), found.microphones.len());
                (found.outputs, found.microphones)
            }
            Err(error) => {
                log::warn!("Could not list audio devices: {error:#}");
                (Vec::new(), Vec::new())
            }
        };
        self.emit(CaptureToLauncher::Ready(ReadyInfo {
            protocol_version: PROTOCOL_VERSION,
            engine_version: env!("CARGO_PKG_VERSION").into(),
            available_encoders: available,
            capabilities: self.capabilities.clone(),
            adapter: adapter_name(),
            audio_devices,
            microphones,
            supports_game_only_audio: true,
            gpu_driver: gpu_driver(),
        }));

        let mut next_status = Instant::now() + STATUS_EVERY;
        loop {
            let wait = next_status.saturating_duration_since(Instant::now());
            match commands.recv_timeout(wait) {
                Ok(LauncherToCapture::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(command) => self.handle(command),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if Instant::now() >= next_status {
                self.report();
                next_status = Instant::now() + STATUS_EVERY;
            }
        }
        self.pipeline = None;
        for save in self.saves.drain(..) {
            let _ = save.join();
        }
    }

    fn handle(&mut self, command: LauncherToCapture) {
        match command {
            LauncherToCapture::Configure(config) => {
                self.config = Some(config);
                self.rebuild();
            }
            LauncherToCapture::AttachWindow { pid } => {
                if !std::path::Path::new(&format!("/proc/{pid}")).exists() {
                    log::info!("Process {pid} has already exited; nothing to record");
                    self.attached = None;
                    self.pipeline = None;
                    return;
                }
                let target = if screencast::is_hooked(pid) {
                    Target::Hook(pid)
                } else {
                    Target::Screen { kind: Kind::Window, key: screencast::executable_of(pid), pid: Some(pid) }
                };
                log::info!("Attaching to process {pid} as {target:?}");
                self.attach(target);
            }
            LauncherToCapture::AttachScreen { device } => {
                log::info!("Attaching to screen {device}");
                self.attach(Target::Screen { kind: Kind::Monitor, key: device, pid: None });
            }
            LauncherToCapture::DetachWindow => {
                log::info!("Detaching from the game");
                self.attached = None;
                self.pipeline = None;
            }
            LauncherToCapture::SetBufferEnabled { enabled } => {
                self.buffering = enabled;
                if enabled {
                    self.rebuild();
                } else {
                    self.pipeline = None;
                }
            }
            LauncherToCapture::SaveClip(request) => self.save(request),
            LauncherToCapture::Ping { seq } => self.emit(CaptureToLauncher::Pong { seq }),
            LauncherToCapture::TrimClip(request) => crate::edits::trim_clip(self.emitter(), request),
            LauncherToCapture::ExportVertical(request) => crate::edits::export_vertical(self.emitter(), request),
            LauncherToCapture::ExportGif(request) => crate::edits::export_gif(self.emitter(), request),
            LauncherToCapture::CancelExport { destination } => crate::edits::cancel(&destination),
            LauncherToCapture::PrepareAudioPreview(request) => {
                crate::edits::prepare_preview(self.emitter(), request)
            }
            LauncherToCapture::Shutdown => {}
        }
    }

    fn settings(&self) -> Option<(EncoderSettings, u32)> {
        let config = self.config.as_ref()?;
        let (codec, encoder) = select_encoder(config.codec, config.encoder, &self.capabilities)?;
        Some((
            EncoderSettings {
                width: config.width.max(2) & !1,
                height: config.height.max(2) & !1,
                fps: config.fps.clamp(1, 240),
                bitrate_kbps: config.bitrate_kbps.max(500),
                gop_seconds: config.gop_seconds,
                codec,
                encoder,
            },
            config.buffer_seconds,
        ))
    }

    fn attach(&mut self, target: Target) {
        if self.attached.as_ref() == Some(&target) && self.pipeline.is_some() {
            return;
        }
        self.attached = Some(target);
        self.pipeline = None;
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let Some(target) = self.attached.clone().filter(|_| self.buffering) else {
            return;
        };
        let Some((settings, buffer_seconds)) = self.settings() else {
            if self.config.is_some() {
                self.emit_error(ErrorCode::EncoderUnavailable, "no video encoder works on this system".into(), false);
            }
            return;
        };
        let audio_plan = self.config.as_ref().and_then(|config| audio::AudioPlan::from_config(config, target.pid()));
        if self
            .pipeline
            .as_ref()
            .is_some_and(|p| p.target == target && p.settings == settings && p.audio_plan == audio_plan)
        {
            return;
        }
        self.pipeline = None;
        self.reported_failure = false;
        match Pipeline::start(target, settings, buffer_seconds, audio_plan) {
            Ok(pipeline) => self.pipeline = Some(pipeline),
            Err(error) => self.emit_error(ErrorCode::GraphicsDevice, format!("{error:#}"), true),
        }
    }

    fn report(&mut self) {
        let mut status = StatusReport {
            state: CaptureState::Idle,
            buffer_fill_seconds: 0.0,
            buffer_bytes: 0,
            capture_fps: 0.0,
            encode_fps: 0.0,
            dropped_frames: 0,
            dropped_before_keyframe: 0,
            encode_latency_ms_p99: 0.0,
            capture_method: None,
            retry_in_seconds: None,
            active_codec: None,
            active_encoder: None,
        };
        if let Some(pipeline) = self.pipeline.as_ref() {
            if let Some((code, failure)) = pipeline.failure() {
                status.state = CaptureState::Failed;
                if !self.reported_failure {
                    self.reported_failure = true;
                    self.emit_error(code, failure, true);
                }
            } else {
                let shared = &pipeline.shared;
                status.state = if shared.receiving.load(Ordering::Relaxed) {
                    CaptureState::Buffering
                } else {
                    CaptureState::Attaching
                };
                let captured = shared.captured.load(Ordering::Relaxed);
                let encoded = shared.encoded.load(Ordering::Relaxed);
                let elapsed = self.last_counts.2.elapsed().as_secs_f32().max(0.001);
                status.capture_fps = captured.saturating_sub(self.last_counts.0) as f32 / elapsed;
                status.encode_fps = encoded.saturating_sub(self.last_counts.1) as f32 / elapsed;
                self.last_counts = (captured, encoded, Instant::now());
                status.dropped_frames = shared.dropped.load(Ordering::Relaxed);
                status.encode_latency_ms_p99 = shared.latency_us_max.swap(0, Ordering::Relaxed) as f32 / 1000.0;
                let ring = pipeline.ring.lock().unwrap_or_else(|e| e.into_inner());
                status.buffer_fill_seconds = ring.duration_seconds() as f32;
                status.buffer_bytes = ring.bytes();
                status.dropped_before_keyframe = ring.dropped_before_first_keyframe();
                status.capture_method = Some(pipeline.method());
                status.active_codec = Some(pipeline.settings.codec);
                status.active_encoder = Some(pipeline.settings.encoder);
            }
        } else if self.attached.is_some() && !self.buffering {
            status.state = CaptureState::Paused;
        }
        self.emit(CaptureToLauncher::Status(status));
    }

    fn save(&mut self, request: SaveClipRequest) {
        if !self.buffering {
            self.emit_error(ErrorCode::Paused, "recording is paused, so there is nothing to cut".into(), true);
            return;
        }
        let (Some(pipeline), Some(config)) = (self.pipeline.as_ref(), self.config.as_ref()) else {
            self.emit_error(ErrorCode::NotRecording, "nothing is being recorded, so there is nothing to cut".into(), true);
            return;
        };
        let ring = pipeline.ring.clone();
        let settings = pipeline.settings;
        let extradata = pipeline.extradata();
        let still = pipeline.still();
        let audio = pipeline.audio_tap();
        let output_dir = config.output_dir.clone();
        let events = self.events.clone();
        let spawned = std::thread::Builder::new().name("nrc-save".into()).spawn(move || {
            let post = Duration::from_secs(request.post_roll_seconds as u64);
            if !post.is_zero() {
                std::thread::sleep(post);
            }
            let (clip, ended_at_ms) = {
                let ring = ring.lock().unwrap_or_else(|e| e.into_inner());
                let post_ticks = (post.as_secs_f64() * TIME_BASE_DEN as f64) as i64;
                let clip = ring.extract_around(
                    ring.newest_pts().saturating_sub(post_ticks),
                    request.pre_roll_seconds as f32,
                    request.post_roll_seconds as f32,
                );
                let ended_at_ms = clip.as_ref().and_then(|clip| ring.recorded_until_ms(clip));
                (clip, ended_at_ms)
            };
            let fail = |code: ErrorCode, message: String, source: Option<PathBuf>| {
                log::error!("{code:?}: {message}");
                let _ = events.send(CaptureToLauncher::Error(CaptureError {
                    code,
                    message,
                    recoverable: true,
                    source,
                    destination: None,
                }));
            };
            let Some(clip) = clip else {
                fail(ErrorCode::BufferEmpty, "the replay buffer holds nothing to cut".into(), None);
                return;
            };
            let created = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0).to_string();
            let path = reserve_path(&output_dir, &created, &request.reason.slug());
            let track = TrackInfo {
                width: settings.width,
                height: settings.height,
                fps: settings.fps,
                time_base_den: TIME_BASE_DEN as i64,
                codec: settings.codec,
                extradata,
            };
            let (audio_tracks, described_audio) = audio.map(|tap| tap.cut(&clip)).unwrap_or_default();
            match write_mp4(&clip, &path, &track, &audio_tracks) {
                Ok(written) => {
                    log::info!("Saved {:.1}s clip to {}", written.duration_seconds, written.path.display());
                    let thumbnail = still.and_then(|still| write_thumbnail(&still, &written.path));
                    let _ = events.send(CaptureToLauncher::ClipSaved(ClipManifest {
                        path: written.path,
                        thumbnail,
                        duration_seconds: written.duration_seconds as f32,
                        width: written.width,
                        height: written.height,
                        fps: settings.fps,
                        bitrate_kbps: settings.bitrate_kbps,
                        size_bytes: written.size_bytes,
                        reason: request.reason,
                        created_at: created,
                        ended_at_ms,
                        audio_tracks: described_audio,
                    }));
                }
                Err(error) => {
                    let _ = std::fs::remove_file(part_path(&path));
                    fail(ErrorCode::ClipWrite, format!("{error:#}"), Some(path));
                }
            }
        });
        match spawned {
            Ok(handle) => {
                self.saves.retain(|save| !save.is_finished());
                self.saves.push(handle);
            }
            Err(error) => self.emit_error(ErrorCode::Internal, format!("could not start the clip writer: {error}"), true),
        }
    }
}

fn write_thumbnail(still: &still::Still, clip: &Path) -> Option<PathBuf> {
    let jpeg = match still::encode_jpeg(still) {
        Ok(jpeg) => jpeg,
        Err(error) => {
            log::warn!("Could not make a thumbnail: {error:#}");
            return None;
        }
    };
    let stem = clip.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let path = std::env::temp_dir().join(format!("norisk-clip-{stem}-{}.thumb.jpg", std::process::id()));
    match std::fs::write(&path, jpeg) {
        Ok(()) => Some(path),
        Err(error) => {
            log::warn!("Could not store the thumbnail: {error}");
            None
        }
    }
}

fn adapter_name() -> String {
    let nvidia = std::fs::read_dir("/proc/driver/nvidia/gpus").ok().and_then(|mut gpus| {
        let gpu = gpus.next()?.ok()?;
        let info = std::fs::read_to_string(gpu.path().join("information")).ok()?;
        info.lines()
            .find_map(|line| line.strip_prefix("Model:"))
            .map(|model| model.trim().to_string())
    });
    nvidia.unwrap_or_else(|| "OpenGL".into())
}

fn gpu_driver() -> Option<String> {
    let version = std::fs::read_to_string("/proc/driver/nvidia/version").ok()?;
    let line = version.lines().next()?;
    let index = line.find("Kernel Module")?;
    line[index..].split_whitespace().nth(2).map(|v| format!("NVIDIA {v}"))
}
