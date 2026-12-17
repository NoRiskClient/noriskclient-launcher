mod encoder;
mod sources;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use norisk_wgc::wgc::Source;
use norisk_wgc::{fit_output, screen, window, BgraFrame, CaptureDevice, CaptureSession, Converter};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaTime, Mid};
use str0m::{Event, Rtc};
use windows::Win32::Graphics::Direct3D11::{ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

use crate::decode::mf::Runtime;
use crate::rtc::{Connection, Peer, Signal};
use crate::stats::Tally;
use encoder::{Encoded, Encoder, Settings, Step};
use crate::source::{Availability, Quality, SourceId};
pub use sources::{game_window, list as list_sources, thumbnail};

const RING: usize = 4;
const QUEUE: usize = 8;
const SEND_WAKE: Duration = Duration::from_millis(2);
const ENCODER_IDLE: Duration = Duration::from_millis(1);
const REPEAT_AFTER: Duration = Duration::from_secs(1);
const SOURCE_GONE: &str = "the shared window or screen is gone";
const SOURCE_CHECK: Duration = Duration::from_millis(500);

pub fn availability() -> Availability {
    if !norisk_wgc::wgc::is_supported() {
        return Availability::Capture;
    }
    match Runtime::start() {
        Ok(_runtime) if encoder::hardware_available() => Availability::Ready,
        _ => Availability::Encoder,
    }
}

pub struct Share {
    stop: Arc<AtomicBool>,
    quality: Arc<AtomicU8>,
    failure: Arc<Mutex<Option<String>>>,
    threads: Vec<JoinHandle<()>>,
}

impl Share {
    pub fn start(http_base: &str, room: &str, token: &str, source: SourceId, quality: Quality) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let quality_cell = Arc::new(AtomicU8::new(quality as u8));
        let failure = Arc::new(Mutex::new(None));
        if !still_the_same(source) {
            *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(SOURCE_GONE.to_owned());
            return Self { stop, quality: quality_cell, failure, threads: Vec::new() };
        }
        let keyframe = Arc::new(AtomicBool::new(true));
        let (packets, received) = mpsc::sync_channel(QUEUE);
        let encode = Encode { source, quality: quality_cell.clone(), keyframe: keyframe.clone(), packets, stop: stop.clone() };
        let sender = Sender { packets: received, keyframe, mid: None, connected: false, tally: Tally::new("screen share send") };
        let signal = Signal::new(http_base, room, "share", token);
        let http_base = http_base.to_owned();
        let threads = [
            spawn("nrc-share-encode", stop.clone(), failure.clone(), move |stop| encode.run(stop)),
            spawn("nrc-share-send", stop.clone(), failure.clone(), move |stop| send(&http_base, signal, sender, stop)),
        ];
        Self { stop, quality: quality_cell, failure, threads: threads.into_iter().flatten().collect() }
    }

    pub fn set_quality(&self, quality: Quality) {
        self.quality.store(quality as u8, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        !self.threads.is_empty() && self.threads.iter().all(|t| !t.is_finished())
    }

    pub fn failure(&self) -> Option<String> {
        self.failure.lock().ok()?.clone()
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn spawn(name: &str, stop: Arc<AtomicBool>, failure: Arc<Mutex<Option<String>>>, run: impl FnOnce(&AtomicBool) -> Result<(), String> + Send + 'static) -> Option<JoinHandle<()>> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let result = run(&stop);
            let stopped = stop.swap(true, Ordering::Relaxed);
            match result {
                Err(e) if !stopped => {
                    log::warn!("screen share stopped: {e}");
                    if let Ok(mut failure) = failure.lock() {
                        failure.get_or_insert(e);
                    }
                }
                _ => log::info!("screen share ended"),
            }
        })
        .ok()
}

fn send(http_base: &str, signal: Signal, mut sender: Sender, stop: &AtomicBool) -> Result<(), String> {
    let Some(mut connection) = Connection::open(http_base, &signal, Direction::SendOnly, stop)? else { return Ok(()) };
    sender.mid = Some(connection.mid);
    let pumped = connection.pump(stop, &mut sender);
    sender.tally.report_now();
    signal.leave();
    pumped?;
    Err("the share server closed the connection".into())
}

struct Sender {
    packets: Receiver<Encoded>,
    keyframe: Arc<AtomicBool>,
    mid: Option<Mid>,
    connected: bool,
    tally: Tally,
}

impl Peer for Sender {
    fn on_event(&mut self, _: &mut Rtc, event: Event) {
        match event {
            Event::Connected => {
                self.connected = true;
                self.keyframe.store(true, Ordering::Relaxed);
            }
            Event::KeyframeRequest(_) => {
                self.tally.add("keyframe_requests", 1);
                self.keyframe.store(true, Ordering::Relaxed);
            }
            other => self.tally.link_stats(&other),
        }
    }

    fn tick(&mut self, rtc: &mut Rtc) -> Result<(), String> {
        self.tally.report_sometimes();
        while let Ok(packet) = self.packets.try_recv() {
            if !self.connected {
                continue;
            }
            self.tally.add("frames", 1);
            self.tally.add("keyframes", packet.keyframe as u64);
            self.tally.add("bytes", packet.annex_b.len() as u64);
            self.tally.max("max_frame", packet.annex_b.len() as u64);
            let Some(writer) = self.mid.and_then(|mid| rtc.writer(mid)) else { continue };
            let Some(pt) = writer.payload_params().find(|p| p.spec().codec == Codec::H264).map(|p| p.pt()) else {
                return Err("the share server accepts no h264".into());
            };
            let time = MediaTime::new(rtp_time(packet.time_100ns), Frequency::NINETY_KHZ);
            writer.write(pt, Instant::now(), time, packet.annex_b).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn idle_wake(&self) -> Duration {
        SEND_WAKE
    }
}

fn rtp_time(time_100ns: i64) -> u64 {
    time_100ns.max(0) as u64 * 9 / 1000
}

struct Encode {
    source: SourceId,
    quality: Arc<AtomicU8>,
    keyframe: Arc<AtomicBool>,
    packets: SyncSender<Encoded>,
    stop: Arc<AtomicBool>,
}

struct Ready {
    texture: ID3D11Texture2D,
}

struct Target {
    converter: Converter,
    textures: Vec<ID3D11Texture2D>,
    next: usize,
}

#[derive(Default)]
struct Frames {
    target: Mutex<Option<Target>>,
    latest: Mutex<Option<Ready>>,
}

unsafe impl Send for Frames {}
unsafe impl Sync for Frames {}

impl Frames {
    fn take(&self, frame: BgraFrame<'_>) {
        let Ok(mut target) = self.target.lock() else { return };
        let Some(target) = target.as_mut() else { return };
        let texture = target.textures[target.next].clone();
        target.next = (target.next + 1) % target.textures.len();
        match target.converter.convert(frame.texture, (frame.width, frame.height), &texture, 0) {
            Ok(()) => {
                if let Ok(mut latest) = self.latest.lock() {
                    *latest = Some(Ready { texture });
                }
            }
            Err(e) => log::debug!("screen share frame dropped: {e:#}"),
        }
    }
}

impl Encode {
    fn run(self, stop: &AtomicBool) -> Result<(), String> {
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
        let _runtime = Runtime::start()?;
        let source = sources::resolve(self.source).ok_or(SOURCE_GONE)?;
        let device = match source {
            Source::Window(hwnd) => CaptureDevice::new_for_window(hwnd),
            Source::Screen(monitor) => CaptureDevice::new_for_monitor(monitor),
        }
        .map_err(|e| format!("{e:#}"))?;
        let frames = Arc::new(Frames::default());
        let mut quality = self.current_quality();
        let mut encoder = self.prepare(&device, source, quality, &frames)?;
        let mut session = capture(&device, source, quality, &frames)?;
        let started = Instant::now();
        let mut need_input = 0usize;
        let mut last: Option<Ready> = None;
        let mut last_input = Instant::now();
        let mut checked = Instant::now();
        while !stop.load(Ordering::Relaxed) && !self.stop.load(Ordering::Relaxed) {
            if self.current_quality() != quality {
                let previous = quality;
                quality = self.current_quality();
                encoder = self.prepare(&device, source, quality, &frames)?;
                if quality.fps() != previous.fps() {
                    drop(session);
                    session = capture(&device, source, quality, &frames)?;
                }
                need_input = 0;
                last = None;
                self.keyframe.store(true, Ordering::Relaxed);
            }
            let busy = match encoder.step()? {
                Step::NeedInput => {
                    need_input += 1;
                    true
                }
                Step::Output(packet) => {
                    self.deliver(packet);
                    true
                }
                Step::Idle => false,
            };
            let fed = need_input > 0 && {
                let fresh = frames.latest.lock().ok().and_then(|mut latest| latest.take());
                let repeat = self.keyframe.load(Ordering::Relaxed) || last_input.elapsed() >= REPEAT_AFTER;
                match fresh.or_else(|| last.take().filter(|_| repeat)) {
                    Some(frame) => {
                        let keyframe = self.keyframe.swap(false, Ordering::Relaxed);
                        encoder.encode(&frame.texture, started.elapsed().as_nanos() as i64 / 100, keyframe)?;
                        need_input -= 1;
                        last = Some(frame);
                        last_input = Instant::now();
                        true
                    }
                    None => false,
                }
            };
            if checked.elapsed() >= SOURCE_CHECK {
                checked = Instant::now();
                if !still_the_same(self.source) {
                    return Err(SOURCE_GONE.to_owned());
                }
            }
            if !busy && !fed {
                std::thread::sleep(ENCODER_IDLE);
            }
        }
        Ok(())
    }

    fn current_quality(&self) -> Quality {
        Quality::from_index(self.quality.load(Ordering::Relaxed)).unwrap_or(Quality::FullHd30)
    }

    fn deliver(&self, packet: Encoded) {
        if let Err(TrySendError::Full(_)) = self.packets.try_send(packet) {
            log::info!("screen share send queue full, frame dropped");
            self.keyframe.store(true, Ordering::Relaxed);
        }
    }

    fn prepare(&self, device: &CaptureDevice, source: Source, quality: Quality, frames: &Frames) -> Result<Encoder, String> {
        let size = fit_output(source_size(source).unwrap_or(quality.cap()), quality.cap());
        let window = match source {
            Source::Window(hwnd) => Some(hwnd),
            Source::Screen(_) => None,
        };
        let converter = Converter::for_window(device, size, quality.fps(), window).map_err(|e| format!("{e:#}"))?;
        let textures = (0..RING).map(|_| nv12_texture(device, size)).collect::<Result<Vec<_>, _>>()?;
        if let Ok(mut target) = frames.target.lock() {
            *target = Some(Target { converter, textures, next: 0 });
        }
        if let Ok(mut latest) = frames.latest.lock() {
            *latest = None;
        }
        Encoder::new(&device.device, Settings { width: size.0, height: size.1, fps: quality.fps(), bitrate: quality.bitrate() })
    }
}

fn capture(device: &CaptureDevice, source: Source, quality: Quality, frames: &Arc<Frames>) -> Result<CaptureSession, String> {
    let sink = frames.clone();
    CaptureSession::start(device.clone(), source, quality.fps(), true, move |frame: BgraFrame<'_>| sink.take(frame)).map_err(|e| format!("{e:#}"))
}

fn source_size(source: Source) -> Option<(u32, u32)> {
    match source {
        Source::Window(hwnd) => window::client_size(hwnd),
        Source::Screen(monitor) => screen::screens().into_iter().find(|s| s.monitor == monitor).map(|s| (s.width, s.height)),
    }
}

fn still_the_same(id: SourceId) -> bool {
    sources::resolve(id).is_some()
}

fn nv12_texture(device: &CaptureDevice, (width, height): (u32, u32)) -> Result<ID3D11Texture2D, String> {
    let describe = |bind: u32| D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: height,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_NV12,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: bind,
        ..Default::default()
    };
    let create = |desc: D3D11_TEXTURE2D_DESC| {
        let mut texture = None;
        unsafe { device.device.CreateTexture2D(&desc, None, Some(&mut texture)) }.ok().and(texture)
    };
    create(describe((D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32))
        .or_else(|| create(describe(D3D11_BIND_RENDER_TARGET.0 as u32)))
        .ok_or_else(|| format!("no {width}x{height} video surface on this graphics card"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_caps_fit_the_source_without_upscaling() {
        assert_eq!(fit_output((2560, 1440), Quality::FullHd30.cap()), (1920, 1080));
        assert_eq!(fit_output((854, 480), Quality::Hd30.cap()), (854, 480));
    }

    #[test]
    fn rtp_time_runs_at_ninety_khz() {
        assert_eq!(rtp_time(10_000_000), 90_000);
        assert_eq!(rtp_time(-1), 0);
    }

    #[test]
    fn a_vanished_or_reused_source_is_refused_and_nothing_is_captured() {
        let gone = SourceId::Window { hwnd: 1, pid: 1, class: 1 };
        let reused = list_sources(None).into_iter().find_map(|s| match s.id {
            SourceId::Window { hwnd, pid, class } => Some(SourceId::Window { hwnd, pid: pid + 1, class }),
            SourceId::Screen(_) => None,
        });
        for id in [Some(gone), Some(SourceId::Screen(1)), reused].into_iter().flatten() {
            assert!(sources::resolve(id).is_none(), "{id:?} resolved");
            let (packets, received) = mpsc::sync_channel(4);
            let encode = Encode { source: id, quality: Arc::new(AtomicU8::new(0)), keyframe: Arc::new(AtomicBool::new(true)), packets, stop: Arc::new(AtomicBool::new(false)) };
            assert_eq!(encode.run(&AtomicBool::new(false)), Err(SOURCE_GONE.to_owned()));
            assert!(received.try_recv().is_err(), "no frame left the encoder");
        }
        let share = Share::start("http://10.255.255.1:8211", "room", "token", gone, Quality::Hd30);
        let started = Instant::now();
        while share.is_running() && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!share.is_running());
        assert_eq!(share.failure().as_deref(), Some(SOURCE_GONE));
        assert!(started.elapsed() < Duration::from_millis(100), "refused before any thread or network");
    }

    #[test]
    #[ignore = "needs a screen and a hardware h264 encoder"]
    fn this_computer_can_share() {
        assert_eq!(availability(), Availability::Ready);
    }

    #[test]
    #[ignore = "needs a screen and a hardware h264 encoder"]
    fn the_primary_screen_encodes_to_h264_with_parameter_sets() {
        let screen = list_sources(None).into_iter().find(|s| s.primary).expect("primary screen");
        let (packets, received) = mpsc::sync_channel(64);
        let stop = Arc::new(AtomicBool::new(false));
        let encode = Encode { source: screen.id, quality: Arc::new(AtomicU8::new(Quality::FullHd60 as u8)), keyframe: Arc::new(AtomicBool::new(true)), packets, stop: stop.clone() };
        let worker = std::thread::spawn(move || encode.run(&AtomicBool::new(false)));
        let mut got = Vec::new();
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until {
            if let Ok(packet) = received.recv_timeout(Duration::from_millis(100)) {
                got.push(packet);
            }
        }
        stop.store(true, Ordering::Relaxed);
        worker.join().unwrap().unwrap();
        assert!(!got.is_empty(), "no encoded frames");
        assert!(encoder::has_sps(&got[0].annex_b), "first frame lacks parameter sets");
        eprintln!("{} frames, first {} bytes", got.len(), got[0].annex_b.len());
    }
}
