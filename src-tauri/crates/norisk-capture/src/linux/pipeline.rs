use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use norisk_frameshm::FrameShm;
use norisk_ipc::frame_shm_name as shm_name;

use super::audio::{AudioCapture, AudioPlan, AudioTap};
use super::screencast::{Failure, Kind, ScreenSource};
use super::encoder::{EncoderSettings, VideoEncoder, TIME_BASE_DEN};
use super::still::Still;
use crate::buffer::RingBuffer;

const STALE_AFTER: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Shared {
    pub extradata: Mutex<Vec<u8>>,
    pub encoder: Mutex<Option<&'static str>>,
    pub failure: Mutex<Option<String>>,
    pub receiving: AtomicBool,
    pub captured: AtomicU64,
    pub encoded: AtomicU64,
    pub dropped: AtomicU64,
    pub latency_us_max: AtomicU64,
    pub still: Mutex<Option<Still>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Hook(u32),
    Screen { kind: Kind, key: String, pid: Option<u32> },
}

impl Target {
    pub fn pid(&self) -> Option<u32> {
        match self {
            Target::Hook(pid) => Some(*pid),
            Target::Screen { pid, .. } => *pid,
        }
    }
}

enum Source {
    Hook(FrameShm),
    Screen(ScreenSource),
}

impl Source {
    fn read_latest(&self, after: u64, out: &mut Vec<u8>) -> Option<norisk_frameshm::FrameInfo> {
        match self {
            Source::Hook(shm) => shm.read_latest(after, out),
            Source::Screen(screen) => screen.read_latest(after, out),
        }
    }
}

pub struct Pipeline {
    pub target: Target,
    pub settings: EncoderSettings,
    pub ring: Arc<Mutex<RingBuffer>>,
    pub shared: Arc<Shared>,
    pub audio_plan: Option<AudioPlan>,
    pub audio: Option<AudioCapture>,
    failure: Failure,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Pipeline {
    pub fn start(target: Target, settings: EncoderSettings, buffer_seconds: u32, audio_plan: Option<AudioPlan>) -> Result<Self> {
        let origin = Instant::now();
        let ring = Arc::new(Mutex::new(RingBuffer::new(buffer_seconds as f32 + settings.gop_seconds, TIME_BASE_DEN as i64)));
        let shared = Arc::new(Shared::default());
        let stop = Arc::new(AtomicBool::new(false));
        let failure = Arc::new(Mutex::new(None));
        let source = match &target {
            Target::Hook(pid) => {
                let shm = FrameShm::create(&shm_name(*pid), settings.width as usize * settings.height as usize * 4)
                    .with_context(|| format!("could not create the frame exchange for process {pid}"))?;
                shm.set_target_size(settings.width, settings.height);
                log::info!(
                    "Waiting for frames from process {pid} at {}x{}@{} on {}",
                    settings.width,
                    settings.height,
                    settings.fps,
                    shm_name(*pid)
                );
                Source::Hook(shm)
            }
            Target::Screen { kind, key, pid } => {
                log::info!("Recording the {kind:?} {key} at {}x{}@{}", settings.width, settings.height, settings.fps);
                Source::Screen(ScreenSource::start(*kind, key.clone(), *pid, settings.width, settings.height, failure.clone())?)
            }
        };
        let thread = {
            let (ring, shared, stop) = (ring.clone(), shared.clone(), stop.clone());
            std::thread::Builder::new()
                .name("nrc-linux-capture".into())
                .spawn(move || {
                    if let Err(error) = run(source, settings, origin, &ring, &shared, &stop) {
                        log::error!("The capture pipeline stopped: {error:#}");
                        *shared.failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("{error:#}"));
                    }
                    shared.receiving.store(false, Ordering::Relaxed);
                })?
        };
        let window = buffer_seconds as f32 + settings.gop_seconds;
        let audio = audio_plan
            .as_ref()
            .map(|plan| AudioCapture::start(origin, window, plan))
            .transpose()
            .unwrap_or_else(|error| {
                log::warn!("Recording without audio: {error:#}");
                None
            });
        Ok(Self { target, settings, ring, shared, audio_plan, audio, failure, stop, thread: Some(thread) })
    }

    pub fn failure(&self) -> Option<(norisk_ipc::ErrorCode, String)> {
        self.shared
            .failure
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .map(|message| (norisk_ipc::ErrorCode::EncoderUnavailable, message))
            .or_else(|| self.failure.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    pub fn method(&self) -> norisk_ipc::CaptureMethod {
        match self.target {
            Target::Hook(_) => norisk_ipc::CaptureMethod::GraphicsHook,
            Target::Screen { kind: Kind::Window, .. } => norisk_ipc::CaptureMethod::WindowCapture,
            Target::Screen { kind: Kind::Monitor, .. } => norisk_ipc::CaptureMethod::ScreenCapture,
        }
    }

    pub fn still(&self) -> Option<Still> {
        self.shared.still.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn audio_tap(&self) -> Option<AudioTap> {
        self.audio.as_ref().map(|audio| audio.tap.clone())
    }

    pub fn extradata(&self) -> Vec<u8> {
        self.shared.extradata.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    source: Source,
    settings: EncoderSettings,
    origin: Instant,
    ring: &Mutex<RingBuffer>,
    shared: &Shared,
    stop: &AtomicBool,
) -> Result<()> {
    let mut encoder = VideoEncoder::open(settings)?;
    log::info!("Encoding with {} at {} kbps", encoder.name(), settings.bitrate_kbps);
    *shared.extradata.lock().unwrap_or_else(|e| e.into_inner()) = encoder.extradata().to_vec();
    *shared.encoder.lock().unwrap_or_else(|e| e.into_inner()) = Some(encoder.name());

    let interval = Duration::from_nanos(1_000_000_000 / settings.fps.max(1) as u64);
    let mut incoming = Vec::new();
    let mut current = Vec::new();
    let mut stride = 0usize;
    let mut sequence = 0u64;
    let mut last_frame_at: Option<Instant> = None;
    let mut ticks = 0i64;
    let mut warned_size = false;
    let mut next_tick = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        if let Some(info) = source.read_latest(sequence, &mut incoming) {
            sequence = info.sequence;
            if (info.width, info.height) == (settings.width, settings.height) && !info.flipped {
                std::mem::swap(&mut incoming, &mut current);
                stride = info.stride as usize;
                last_frame_at = Some(Instant::now());
                shared.captured.fetch_add(1, Ordering::Relaxed);
                let latency = norisk_frameshm::monotonic_ns().saturating_sub(info.pts_ns) / 1000;
                shared.latency_us_max.fetch_max(latency, Ordering::Relaxed);
            } else if !warned_size {
                warned_size = true;
                log::debug!(
                    "Skipping {}x{} frames until the game scales them to {}x{}",
                    info.width,
                    info.height,
                    settings.width,
                    settings.height
                );
            }
        }

        let fresh = last_frame_at.is_some_and(|at| at.elapsed() < STALE_AFTER);
        if shared.receiving.swap(fresh, Ordering::Relaxed) != fresh {
            log::info!("{}", if fresh { "Frames are arriving from the game" } else { "The game stopped sending frames" });
        }

        if fresh {
            let pts = (next_tick.saturating_duration_since(origin).as_nanos() * TIME_BASE_DEN as u128 / 1_000_000_000) as i64;
            let packets = encoder.encode(&current, stride, pts)?;
            if ticks % (settings.fps.max(2) as i64 / 2) == 0 {
                let still = Still { data: current.clone(), width: settings.width, height: settings.height, stride };
                *shared.still.lock().unwrap_or_else(|e| e.into_inner()) = Some(still);
            }
            ticks += 1;
            shared.encoded.fetch_add(1, Ordering::Relaxed);
            if !packets.is_empty() {
                let mut ring = ring.lock().unwrap_or_else(|e| e.into_inner());
                for packet in packets {
                    ring.push(packet);
                }
            }
        }

        next_tick += interval;
        let now = Instant::now();
        match next_tick.checked_duration_since(now) {
            Some(wait) => std::thread::sleep(wait),
            None => {
                let behind = now.duration_since(next_tick);
                if behind > interval * 4 {
                    shared.dropped.fetch_add((behind.as_nanos() / interval.as_nanos()) as u64, Ordering::Relaxed);
                    next_tick = now;
                }
            }
        }
    }
    Ok(())
}
