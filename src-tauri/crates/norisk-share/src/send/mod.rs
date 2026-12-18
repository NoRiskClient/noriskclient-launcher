mod encoder;
mod pacer;
mod sources;

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use norisk_wgc::wgc::{HeldFrame, Source};
use norisk_wgc::{fit_output, screen, window, CaptureDevice, CaptureSession, Converter};
use str0m::channel::ChannelId;
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaTime, Mid};
use str0m::{Event, Rtc};
use windows::Win32::Graphics::Direct3D11::{ID3D11Texture2D, D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_NV12, DXGI_SAMPLE_DESC};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

use crate::decode::mf::Runtime;
use crate::layer::{self, Layer};
use crate::receive::Waker;
use crate::rtc::{Connection, Peer, Signal};
use crate::stats::Tally;
use encoder::{Encoded, Encoder, Settings, Step};
use pacer::Pacer;
use crate::source::{Availability, Quality, SourceId};
pub use sources::{game_window, list as list_sources, thumbnail};

const RING: usize = 4;
const SMALLEST_SIDE: u32 = 160;
const QUEUE: usize = 12;
const SEND_WAKE: Duration = Duration::from_millis(100);
const ENCODER_IDLE: Duration = Duration::from_millis(1);
const CAPTURE_EVERY: Duration = Duration::from_micros(7500);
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
        let layers = new_layers();
        let (packets, received) = mpsc::sync_channel(QUEUE);
        let waker = Waker::default();
        let encode = Encode { source, quality: quality_cell.clone(), layers: layers.clone(), packets, waker: waker.clone(), stop: stop.clone() };
        let sender = Sender { packets: received, layers, mid: None, channel: None, connected: false, told_missing: false, tally: Tally::new("screen share send") };
        let signal = Signal::new(http_base, room, "share", token);
        let http_base = http_base.to_owned();
        let threads = [
            spawn("nrc-share-encode", stop.clone(), failure.clone(), move |stop| encode.run(stop)),
            spawn("nrc-share-send", stop.clone(), failure.clone(), move |stop| send(&http_base, signal, sender, waker, stop)),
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

fn send(http_base: &str, signal: Signal, mut sender: Sender, waker: Waker, stop: &AtomicBool) -> Result<(), String> {
    let Some(mut connection) = Connection::open(http_base, &signal, Direction::SendOnly, Some(layer::simulcast()), waker, stop)? else { return Ok(()) };
    sender.mid = Some(connection.mid);
    sender.channel = Some(connection.channel);
    let pumped = connection.pump(stop, &mut sender);
    sender.tally.report_now();
    pumped?;
    Err("the share server closed the connection".into())
}

#[derive(Default)]
struct LayerState {
    keyframe: AtomicBool,
    paused: AtomicBool,
    missing: AtomicBool,
}

type Layers = Arc<[LayerState; 2]>;

fn new_layers() -> Layers {
    let layers: Layers = Arc::default();
    for state in layers.iter() {
        state.keyframe.store(true, Ordering::Relaxed);
    }
    layers
}

struct Sender {
    packets: Receiver<(Layer, Encoded)>,
    layers: Layers,
    mid: Option<Mid>,
    channel: Option<ChannelId>,
    connected: bool,
    told_missing: bool,
    tally: Tally,
}

impl Peer for Sender {
    fn on_event(&mut self, _: &mut Rtc, event: Event) {
        match event {
            Event::Connected => {
                self.connected = true;
                self.request_keyframe(None);
            }
            Event::KeyframeRequest(req) => {
                self.tally.add("keyframe_requests", 1);
                self.request_keyframe(Layer::from_rid(req.rid));
            }
            Event::ChannelData(data) if Some(data.id) == self.channel => {
                if let Some(wanted) = layer::parse_wants(&data.data) {
                    self.follow_wants(wanted);
                }
            }
            other => self.tally.link_stats(&other),
        }
    }

    fn tick(&mut self, rtc: &mut Rtc) -> Result<(), String> {
        self.tally.report_sometimes();
        self.tell_missing(rtc);
        while let Ok((layer, packet)) = self.packets.try_recv() {
            if !self.connected {
                continue;
            }
            self.count(layer, &packet);
            let Some(writer) = self.mid.and_then(|mid| rtc.writer(mid)) else { continue };
            let Some(pt) = writer.payload_params().find(|p| p.spec().codec == Codec::H264).map(|p| p.pt()) else {
                return Err("the share server accepts no h264".into());
            };
            let time = MediaTime::new(rtp_time(packet.time_100ns), Frequency::NINETY_KHZ);
            writer.rid(layer.rid()).write(pt, Instant::now(), time, packet.annex_b).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn idle_wake(&self) -> Duration {
        SEND_WAKE
    }
}

impl Sender {
    fn tell_missing(&mut self, rtc: &mut Rtc) {
        if self.told_missing || !self.layers[Layer::Low.index()].missing.load(Ordering::Relaxed) {
            return;
        }
        let Some(mut channel) = self.channel.and_then(|id| rtc.channel(id)) else { return };
        self.told_missing = channel.write(false, layer::ONLY_HIGH).is_ok();
    }

    fn request_keyframe(&self, layer: Option<Layer>) {
        for wanted in Layer::ALL.into_iter().filter(|each| layer.is_none_or(|layer| layer == *each)) {
            self.layers[wanted.index()].keyframe.store(true, Ordering::Relaxed);
        }
    }

    fn follow_wants(&mut self, wanted: [bool; 2]) {
        for (layer, wanted) in Layer::ALL.into_iter().zip(wanted) {
            let state = &self.layers[layer.index()];
            let was_paused = state.paused.swap(!wanted, Ordering::Relaxed);
            if was_paused && wanted {
                state.keyframe.store(true, Ordering::Relaxed);
            }
            if was_paused == wanted {
                log::info!("screen share layer {} {}", layer.name(), if wanted { "resumed" } else { "paused" });
            }
        }
    }

    fn count(&mut self, layer: Layer, packet: &Encoded) {
        let (frames, bytes) = match layer {
            Layer::High => ("frames_h", "bytes_h"),
            Layer::Low => ("frames_l", "bytes_l"),
        };
        self.tally.add(frames, 1);
        self.tally.add(bytes, packet.annex_b.len() as u64);
        self.tally.add("keyframes", packet.keyframe as u64);
        self.tally.max("max_frame", packet.annex_b.len() as u64);
    }
}

fn rtp_time(time_100ns: i64) -> u64 {
    time_100ns.max(0) as u64 * 9 / 1000
}

struct Encode {
    source: SourceId,
    quality: Arc<AtomicU8>,
    layers: Layers,
    packets: SyncSender<(Layer, Encoded)>,
    waker: Waker,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct Latest(Mutex<Option<(u64, Arc<HeldFrame>)>>);

impl Latest {
    fn put(&self, frame: HeldFrame) {
        let Ok(mut latest) = self.0.lock() else { return };
        let number = latest.as_ref().map_or(1, |(number, _)| number + 1);
        let previous = latest.replace((number, Arc::new(frame)));
        drop(latest);
        drop(previous);
    }

    fn get(&self) -> Option<(u64, Arc<HeldFrame>)> {
        self.0.lock().ok()?.clone()
    }
}

struct Lane {
    layer: Layer,
    encoder: Encoder,
    converter: Converter,
    textures: Vec<ID3D11Texture2D>,
    next: usize,
    pacer: Pacer,
    need_input: usize,
}

impl Lane {
    fn convert(&mut self, frame: &HeldFrame) -> Option<ID3D11Texture2D> {
        let texture = self.textures[self.next].clone();
        self.next = (self.next + 1) % self.textures.len();
        match self.converter.convert(&frame.texture, (frame.width, frame.height), &texture, 0) {
            Ok(()) => Some(texture),
            Err(e) => {
                log::debug!("screen share frame dropped: {e:#}");
                None
            }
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
        let latest = Arc::new(Latest::default());
        let mut quality = self.current_quality();
        let mut high = Some(self.prepare(&device, source, Layer::High, quality)?);
        let mut low = self.prepare_low(&device, source, quality);
        let session = capture(&device, source, &latest)?;
        let started = Instant::now();
        let mut checked = Instant::now();
        let mut tally = Tally::new("screen share capture");
        while !stop.load(Ordering::Relaxed) && !self.stop.load(Ordering::Relaxed) {
            if self.current_quality() != quality {
                quality = self.current_quality();
                drop(high.take());
                high = Some(self.prepare(&device, source, Layer::High, quality)?);
            }
            let mut busy = false;
            for lane in high.iter_mut().chain(&mut low) {
                busy |= self.step(lane, &latest, started.elapsed())?;
            }
            if checked.elapsed() >= SOURCE_CHECK {
                checked = Instant::now();
                tally.max("arrived", session.stats().received);
                tally.report_sometimes();
                if !still_the_same(self.source) {
                    return Err(SOURCE_GONE.to_owned());
                }
            }
            if !busy {
                std::thread::sleep(ENCODER_IDLE);
            }
        }
        Ok(())
    }

    fn step(&self, lane: &mut Lane, latest: &Latest, now: Duration) -> Result<bool, String> {
        let busy = match lane.encoder.step()? {
            Step::NeedInput => {
                lane.need_input += 1;
                true
            }
            Step::Output(packet) => {
                self.deliver(lane.layer, packet);
                true
            }
            Step::Idle => false,
        };
        let state = &self.layers[lane.layer.index()];
        if lane.need_input == 0 || state.paused.load(Ordering::Relaxed) {
            return Ok(busy);
        }
        let Some((number, frame)) = latest.get() else { return Ok(busy) };
        let keyframe = state.keyframe.load(Ordering::Relaxed) && lane.pacer.allows_keyframe(now);
        if !lane.pacer.wants(now, number, keyframe) {
            return Ok(busy);
        }
        lane.pacer.sent(now, number, keyframe);
        let Some(texture) = lane.convert(&frame) else { return Ok(busy) };
        if keyframe {
            state.keyframe.store(false, Ordering::Relaxed);
        }
        lane.encoder.encode(&texture, now.as_nanos() as i64 / 100, keyframe)?;
        lane.need_input -= 1;
        Ok(true)
    }

    fn current_quality(&self) -> Quality {
        Quality::from_index(self.quality.load(Ordering::Relaxed)).unwrap_or(Quality::FullHd30)
    }

    fn deliver(&self, layer: Layer, packet: Encoded) {
        if let Err(TrySendError::Full(_)) = self.packets.try_send((layer, packet)) {
            log::info!("screen share send queue full, frame dropped");
            self.layers[layer.index()].keyframe.store(true, Ordering::Relaxed);
        }
        self.waker.wake();
    }

    fn prepare_low(&self, device: &CaptureDevice, source: Source, quality: Quality) -> Option<Lane> {
        match self.prepare(device, source, Layer::Low, quality) {
            Ok(lane) => Some(lane),
            Err(e) => {
                log::warn!("screen share sends only the full size: {e}");
                self.layers[Layer::Low.index()].missing.store(true, Ordering::Relaxed);
                None
            }
        }
    }

    fn prepare(&self, device: &CaptureDevice, source: Source, layer: Layer, quality: Quality) -> Result<Lane, String> {
        let (cap, fps, bitrate) = match layer {
            Layer::High => (quality.cap(), quality.fps(), quality.bitrate()),
            Layer::Low => (Layer::LOW_CAP, Layer::LOW_FPS, Layer::LOW_BITRATE),
        };
        let size = encodable(fit_output(source_size(source).unwrap_or(cap), cap));
        let window = match source {
            Source::Window(hwnd) => Some(hwnd),
            Source::Screen(_) => None,
        };
        let converter = Converter::for_window(device, size, fps, window).map_err(|e| format!("{e:#}"))?;
        let textures = (0..RING).map(|_| nv12_texture(device, size)).collect::<Result<Vec<_>, _>>()?;
        self.layers[layer.index()].keyframe.store(true, Ordering::Relaxed);
        let encoder = Encoder::new(&device.device, Settings { width: size.0, height: size.1, fps, bitrate })?;
        Ok(Lane { layer, encoder, converter, textures, next: 0, pacer: Pacer::new(fps), need_input: 0 })
    }
}

fn encodable((width, height): (u32, u32)) -> (u32, u32) {
    (width.max(SMALLEST_SIDE), height.max(SMALLEST_SIDE))
}

fn capture(device: &CaptureDevice, source: Source, latest: &Arc<Latest>) -> Result<CaptureSession, String> {
    let sink = latest.clone();
    CaptureSession::start_holding(device.clone(), source, CAPTURE_EVERY, true, move |frame| sink.put(frame)).map_err(|e| format!("{e:#}"))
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
    fn narrow_and_flat_windows_get_bars_instead_of_a_size_encoders_refuse() {
        let low = |source| encodable(fit_output(source, Layer::LOW_CAP));
        assert_eq!(low((400, 1000)), (160, 360));
        assert_eq!(low((300, 1000)), (160, 360));
        assert_eq!(low((1920, 120)), (640, 160));
        assert_eq!(low((1920, 1080)), (640, 360));
        assert_eq!(encodable(fit_output((100, 900), Quality::Hd30.cap())), (160, 720));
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
            let encode = Encode { source: id, quality: Arc::new(AtomicU8::new(0)), layers: new_layers(), packets, waker: Waker::default(), stop: Arc::new(AtomicBool::new(false)) };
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
        let encode = Encode { source: screen.id, quality: Arc::new(AtomicU8::new(Quality::FullHd60 as u8)), layers: new_layers(), packets, waker: Waker::default(), stop: stop.clone() };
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
        assert!(encoder::has_sps(&got[0].1.annex_b), "first frame lacks parameter sets");
        eprintln!("{} frames, first {} bytes", got.len(), got[0].1.annex_b.len());
    }
}
