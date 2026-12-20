pub(crate) mod encoder;
pub(crate) mod pacer;
pub(crate) mod sources;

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
pub const SOURCE_GONE: &str = "the shared window or screen is gone";
const SOURCE_CHECK: Duration = Duration::from_millis(500);

pub fn availability() -> Availability {
    if !norisk_wgc::wgc::is_supported() {
        return Availability::Capture;
    }
    let checked = std::thread::spawn(|| Runtime::start().map(|_runtime| encoder::hardware_available())).join();
    match checked {
        Ok(Ok(true)) => Availability::Ready,
        Ok(Err(e)) => {
            log::warn!("screen share encoder check failed: {e}");
            Availability::Encoder
        }
        _ => Availability::Encoder,
    }
}

pub struct Share {
    stop: Arc<AtomicBool>,
    quality: Arc<AtomicU8>,
    failure: Arc<Mutex<Option<String>>>,
    connected: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Share {
    pub fn start(http_base: &str, room: &str, token: &str, source: SourceId, quality: Quality) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let quality_cell = Arc::new(AtomicU8::new(quality as u8));
        let failure = Arc::new(Mutex::new(None));
        let connected = Arc::new(AtomicBool::new(false));
        if !still_the_same(source) {
            *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(SOURCE_GONE.to_owned());
            return Self { stop, quality: quality_cell, failure, connected, threads: Vec::new() };
        }
        let layers = new_layers();
        let (packets, received) = mpsc::sync_channel(QUEUE);
        let waker = Waker::default();
        let encode = Encode { source, quality: quality_cell.clone(), layers: layers.clone(), packets, waker: waker.clone(), stop: stop.clone() };
        let sender = Sender { packets: received, layers, mid: None, channel: None, connected: connected.clone(), told_missing: false, tally: Tally::new("screen share send") };
        let signal = Signal::new(http_base, room, "share", token);
        let http_base = http_base.to_owned();
        let threads = [
            spawn("nrc-share-encode", stop.clone(), failure.clone(), move |stop| encode.run(stop)),
            spawn("nrc-share-send", stop.clone(), failure.clone(), move |stop| send(&http_base, signal, sender, waker, stop)),
        ];
        Self { stop, quality: quality_cell, failure, connected, threads: threads.into_iter().flatten().collect() }
    }

    pub fn set_quality(&self, quality: Quality) {
        self.quality.store(quality as u8, Ordering::Relaxed);
    }

    pub fn is_running(&self) -> bool {
        !self.threads.is_empty() && self.threads.iter().all(|t| !t.is_finished())
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed) && self.is_running()
    }

    pub fn lost_source(&self) -> bool {
        self.failure().as_deref() == Some(SOURCE_GONE)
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
pub struct LayerState {
    keyframe: AtomicBool,
    paused: AtomicBool,
    missing: AtomicBool,
}

pub type Layers = Arc<[LayerState; 2]>;

pub fn new_layers() -> Layers {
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
    connected: Arc<AtomicBool>,
    told_missing: bool,
    tally: Tally,
}

impl Peer for Sender {
    fn on_event(&mut self, _: &mut Rtc, event: Event) {
        match event {
            Event::Connected => {
                self.connected.store(true, Ordering::Relaxed);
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
            if !self.connected.load(Ordering::Relaxed) {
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

pub fn rtp_time(time_100ns: i64) -> u64 {
    time_100ns.max(0) as u64 * 9 / 1000
}

pub struct Encode {
    pub source: SourceId,
    pub quality: Arc<AtomicU8>,
    pub layers: Layers,
    pub packets: SyncSender<(Layer, Encoded)>,
    pub waker: Waker,
    pub stop: Arc<AtomicBool>,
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

pub struct SourceSize {
    built: (u32, u32),
    seen: (u32, u32),
}

impl SourceSize {
    pub fn new(size: (u32, u32)) -> Self {
        Self { built: size, seen: size }
    }

    pub fn settled(&mut self, now: (u32, u32)) -> bool {
        let settled = now == self.seen && now != self.built;
        self.seen = now;
        if settled {
            self.built = now;
        }
        settled
    }
}

struct Lane {
    layer: Layer,
    size: (u32, u32),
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
    pub fn run(self, stop: &AtomicBool) -> Result<(), String> {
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
        let mut size = SourceSize::new(source_size(source).unwrap_or_default());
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
                let now = source_size(source).filter(|(width, height)| *width > 0 && *height > 0);
                if now.is_some_and(|now| size.settled(now)) {
                    for lane in high.iter_mut().chain(&mut low) {
                        self.fit(lane, &device, source, quality);
                    }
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

    fn fit(&self, lane: &mut Lane, device: &CaptureDevice, source: Source, quality: Quality) {
        if lane.size == output_size(source, lane.layer, quality) {
            return;
        }
        match self.prepare(device, source, lane.layer, quality) {
            Ok(fitted) => *lane = fitted,
            Err(e) => log::warn!("screen share layer {} keeps its size: {e}", lane.layer.name()),
        }
    }

    fn prepare(&self, device: &CaptureDevice, source: Source, layer: Layer, quality: Quality) -> Result<Lane, String> {
        let (fps, bitrate) = match layer {
            Layer::High => (quality.fps(), quality.bitrate()),
            Layer::Low => (Layer::LOW_FPS, Layer::LOW_BITRATE),
        };
        let size = output_size(source, layer, quality);
        let window = match source {
            Source::Window(hwnd) => Some(hwnd),
            Source::Screen(_) => None,
        };
        let converter = Converter::for_window(device, size, fps, window).map_err(|e| format!("{e:#}"))?;
        let textures = (0..RING).map(|_| nv12_texture(device, size)).collect::<Result<Vec<_>, _>>()?;
        self.layers[layer.index()].keyframe.store(true, Ordering::Relaxed);
        let encoder = Encoder::new(&device.device, Settings { width: size.0, height: size.1, fps, bitrate })?;
        Ok(Lane { layer, size, encoder, converter, textures, next: 0, pacer: Pacer::new(fps), need_input: 0 })
    }
}

fn output_size(source: Source, layer: Layer, quality: Quality) -> (u32, u32) {
    let cap = match layer {
        Layer::High => quality.cap(),
        Layer::Low => Layer::LOW_CAP,
    };
    encodable(fit_output(source_size(source).unwrap_or(cap), cap))
}

pub fn encodable((width, height): (u32, u32)) -> (u32, u32) {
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
