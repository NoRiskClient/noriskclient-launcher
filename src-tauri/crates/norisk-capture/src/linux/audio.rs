use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use norisk_ipc::{AudioSourceChoice, CaptureConfig};

use super::app_audio::{AppAudio, Apps};
use super::TIME_BASE_DEN;
use crate::audio::denoise::Denoiser;
use crate::audio::encoder::{DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::audio::mix::{apply_gain, fold_to_mono};
use crate::audio::{AudioEncoder, AudioFormat, Mixer, Track, GAME_LABEL, MIC_LABEL, MIX_LABEL};
use crate::buffer::{AudioRing, Clip, Peak, PeakRing};

const LIBRARY: &CStr = c"libpulse-simple.so.0";
const DEFAULT_MONITOR: &str = "@DEFAULT_MONITOR@";
const CHUNK_MS: u32 = 20;
const RESYNC_AFTER_100NS: i64 = 800_000;
const PA_STREAM_RECORD: c_int = 2;
const PA_SAMPLE_FLOAT32LE: c_int = 5;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type NewFn = unsafe extern "C" fn(
    *const c_char,
    *const c_char,
    c_int,
    *const c_char,
    *const c_char,
    *const SampleSpec,
    *const c_void,
    *const BufferAttr,
    *mut c_int,
) -> *mut c_void;
type ReadFn = unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_int) -> c_int;
type LatencyFn = unsafe extern "C" fn(*mut c_void, *mut c_int) -> u64;
type FreeFn = unsafe extern "C" fn(*mut c_void);
type StrErrorFn = unsafe extern "C" fn(c_int) -> *const c_char;

struct Pulse {
    library: *mut c_void,
    new: NewFn,
    read: ReadFn,
    latency: LatencyFn,
    free: FreeFn,
    strerror: StrErrorFn,
}

unsafe impl Send for Pulse {}
unsafe impl Sync for Pulse {}

impl Pulse {
    fn load() -> Result<Self> {
        unsafe {
            let library = libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if library.is_null() {
                bail!("{} is not installed", LIBRARY.to_string_lossy());
            }
            let symbol = |name: &CStr| {
                let found = libc::dlsym(library, name.as_ptr());
                if found.is_null() {
                    Err(anyhow!("{} lacks {}", LIBRARY.to_string_lossy(), name.to_string_lossy()))
                } else {
                    Ok(found)
                }
            };
            let loaded = (|| {
                Ok::<_, anyhow::Error>(Self {
                    library,
                    new: std::mem::transmute::<*mut c_void, NewFn>(symbol(c"pa_simple_new")?),
                    read: std::mem::transmute::<*mut c_void, ReadFn>(symbol(c"pa_simple_read")?),
                    latency: std::mem::transmute::<*mut c_void, LatencyFn>(symbol(c"pa_simple_get_latency")?),
                    free: std::mem::transmute::<*mut c_void, FreeFn>(symbol(c"pa_simple_free")?),
                    strerror: std::mem::transmute::<*mut c_void, StrErrorFn>(symbol(c"pa_strerror")?),
                })
            })();
            if loaded.is_err() {
                libc::dlclose(library);
            }
            loaded
        }
    }

    fn describe(&self, code: c_int) -> String {
        unsafe {
            let text = (self.strerror)(code);
            if text.is_null() {
                format!("error {code}")
            } else {
                CStr::from_ptr(text).to_string_lossy().into_owned()
            }
        }
    }
}

impl Drop for Pulse {
    fn drop(&mut self) {
        unsafe {
            libc::dlclose(self.library);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Feed {
    Output(Option<String>),
    Microphone(Option<String>),
    Programs(Apps),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    pub track: Track,
    pub feed: Feed,
    pub gain: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlan {
    pub sources: Vec<Source>,
    pub denoise: bool,
    pub mono: bool,
}

fn gain(percent: u32) -> f32 {
    percent.min(200) as f32 / 100.0
}

fn chosen(id: Option<&str>) -> Option<String> {
    id.map(str::trim).filter(|id| !id.is_empty()).map(str::to_string)
}

impl AudioPlan {
    pub fn from_config(config: &CaptureConfig, pid: Option<u32>) -> Option<Self> {
        if !config.capture_audio {
            return None;
        }
        let output = chosen(config.audio_device_id.as_deref());
        let choice = if pid.is_some() { config.audio_source } else { AudioSourceChoice::System };
        let mut sources = match (choice, pid) {
            (AudioSourceChoice::GameOnly, Some(pid)) => {
                vec![Source { track: Track::Game, feed: Feed::Programs(Apps::Only(pid)), gain: gain(config.game_volume) }]
            }
            (AudioSourceChoice::Both, Some(pid)) => vec![
                Source { track: Track::Game, feed: Feed::Programs(Apps::Only(pid)), gain: gain(config.game_volume) },
                Source { track: Track::Other, feed: Feed::Programs(Apps::AllBut(pid)), gain: gain(config.other_volume) },
            ],
            _ => {
                let feed = match (chosen(config.excluded_audio_executable.as_deref()), output) {
                    (Some(executable), None) => Feed::Programs(Apps::AllButExecutable(executable)),
                    (_, output) => Feed::Output(output),
                };
                vec![Source { track: Track::Game, feed, gain: gain(config.other_volume) }]
            }
        };
        if config.capture_microphone {
            sources.push(Source {
                track: Track::Microphone,
                feed: Feed::Microphone(chosen(config.microphone_device_id.as_deref())),
                gain: gain(config.microphone_volume),
            });
        }
        Some(Self { sources, denoise: config.microphone_denoise, mono: config.microphone_mono })
    }
}

struct Stream {
    pulse: Arc<Pulse>,
    handle: *mut c_void,
}

unsafe impl Send for Stream {}

impl Stream {
    fn open(pulse: &Arc<Pulse>, device: Option<&str>, name: &str, chunk_bytes: u32) -> Result<Self> {
        let spec = SampleSpec {
            format: PA_SAMPLE_FLOAT32LE,
            rate: OUTPUT_SAMPLE_RATE as u32,
            channels: OUTPUT_CHANNELS as u8,
        };
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: chunk_bytes,
        };
        let app = CString::new("NoRisk Clips")?;
        let stream = CString::new(name)?;
        let device = device.map(CString::new).transpose()?;
        let mut error = 0;
        let handle = unsafe {
            (pulse.new)(
                std::ptr::null(),
                app.as_ptr(),
                PA_STREAM_RECORD,
                device.as_ref().map_or(std::ptr::null(), |device| device.as_ptr()),
                stream.as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut error,
            )
        };
        if handle.is_null() {
            bail!("the sound server refused the {} stream: {}", name.to_lowercase(), pulse.describe(error));
        }
        Ok(Self { pulse: pulse.clone(), handle })
    }

    fn read(&self, buffer: &mut [f32]) -> Result<()> {
        let mut error = 0;
        let rc = unsafe {
            (self.pulse.read)(self.handle, buffer.as_mut_ptr().cast(), std::mem::size_of_val(buffer), &mut error)
        };
        if rc < 0 {
            bail!("reading audio failed: {}", self.pulse.describe(error));
        }
        Ok(())
    }

    fn latency_100ns(&self) -> i64 {
        let mut error = 0;
        let micros = unsafe { (self.pulse.latency)(self.handle, &mut error) };
        if micros == u64::MAX {
            0
        } else {
            (micros as i64).saturating_mul(10)
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            (self.pulse.free)(self.handle);
        }
    }
}

type Sink = Arc<Mutex<dyn FnMut(&[f32], i64) + Send>>;

#[derive(Clone)]
struct Stem {
    label: &'static str,
    ring: Arc<Mutex<AudioRing>>,
    peaks: Arc<Mutex<PeakRing>>,
    extradata: Vec<u8>,
}

fn open_stem(label: &'static str, window_seconds: f32) -> Result<(Stem, Sink)> {
    let format = AudioFormat { sample_rate: OUTPUT_SAMPLE_RATE as u32, channels: OUTPUT_CHANNELS as u16 };
    let mut encoder = AudioEncoder::open(format, DEFAULT_BITRATE)?;
    let extradata = encoder.extradata();
    if extradata.is_empty() {
        bail!("the AAC encoder produced no header for the {label} track");
    }
    let stem = Stem {
        label,
        ring: Arc::new(Mutex::new(AudioRing::new(window_seconds, TIME_BASE_DEN as i64))),
        peaks: Arc::new(Mutex::new(PeakRing::new(
            window_seconds,
            TIME_BASE_DEN as i64,
            format.sample_rate,
            format.channels,
        ))),
        extradata,
    };
    let (ring, peaks) = (stem.ring.clone(), stem.peaks.clone());
    let sink: Sink = Arc::new(Mutex::new(move |samples: &[f32], timestamp: i64| {
        peaks.lock().unwrap_or_else(|e| e.into_inner()).push(samples, timestamp);
        match encoder.push(samples, timestamp) {
            Ok(packets) => {
                if !packets.is_empty() {
                    let mut ring = ring.lock().unwrap_or_else(|e| e.into_inner());
                    for packet in packets {
                        ring.push(packet);
                    }
                }
            }
            Err(error) => log::warn!("Encoding the {label} track failed: {error:#}"),
        }
    }));
    Ok((stem, sink))
}

enum Destination {
    Direct { sink: Sink, gain: f32 },
    Mixed { mixer: Mixer, track: Track, sink: Sink, gain: f32 },
}

impl Destination {
    fn accept(&self, samples: &[f32], timestamp: i64, scratch: &mut Vec<f32>) {
        match self {
            Destination::Direct { sink, gain } => {
                let mut sink = sink.lock().unwrap_or_else(|e| e.into_inner());
                if (gain - 1.0).abs() < f32::EPSILON {
                    (*sink)(samples, timestamp);
                } else {
                    apply_gain(samples, *gain, scratch);
                    (*sink)(scratch, timestamp);
                }
            }
            Destination::Mixed { mixer, track, sink, gain } => {
                let mut sink = sink.lock().unwrap_or_else(|e| e.into_inner());
                for block in mixer.push(*track, samples, timestamp, *gain) {
                    (*sink)(&block.samples, block.timestamp_100ns);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct AudioTap {
    stems: Vec<Stem>,
    mixers: Vec<(Mixer, Sink)>,
}

impl AudioTap {
    fn settle(&self) {
        for (mixer, sink) in &self.mixers {
            let mut sink = sink.lock().unwrap_or_else(|e| e.into_inner());
            for block in mixer.settle() {
                (*sink)(&block.samples, block.timestamp_100ns);
            }
        }
        for stem in &self.stems {
            stem.peaks.lock().unwrap_or_else(|e| e.into_inner()).flush();
        }
    }

    pub fn cut(&self, clip: &Clip) -> (Vec<crate::writer::AudioTrack>, Vec<norisk_ipc::ClipAudioTrack>) {
        self.settle();
        let mut written = Vec::new();
        let mut described = Vec::new();
        for stem in &self.stems {
            let packets = stem.ring.lock().unwrap_or_else(|e| e.into_inner()).extract(clip.start_pts, clip.end_pts);
            if packets.is_empty() {
                log::warn!("Nothing on the {} track covered the clip", stem.label);
                continue;
            }
            let peaks = {
                let ring = stem.peaks.lock().unwrap_or_else(|e| e.into_inner());
                dense_peaks(&ring.extract(clip.playback_start_pts, clip.end_pts), clip)
            };
            described.push(norisk_ipc::ClipAudioTrack {
                label: stem.label.to_string(),
                stream: written.len() as u32,
                adjustable: stem.label != MIX_LABEL,
                peaks,
            });
            written.push(crate::writer::AudioTrack {
                sample_rate: OUTPUT_SAMPLE_RATE as u32,
                channels: OUTPUT_CHANNELS as u32,
                extradata: stem.extradata.clone(),
                packets,
                label: stem.label.to_string(),
            });
        }
        (written, described)
    }
}

pub struct AudioCapture {
    pub tap: AudioTap,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

struct Wiring {
    destinations: Vec<Destination>,
    mono: bool,
    denoise: bool,
}

fn chunk_frames() -> usize {
    (OUTPUT_SAMPLE_RATE as u32 * CHUNK_MS / 1_000) as usize
}

fn chunk_bytes() -> u32 {
    (chunk_frames() * OUTPUT_CHANNELS as usize * std::mem::size_of::<f32>()) as u32
}

struct DeviceInput {
    stream: Stream,
    origin: Instant,
    anchor: Option<i64>,
    frames_since_anchor: i64,
}

impl DeviceInput {
    fn next(&mut self, chunk: &mut [f32]) -> Result<i64> {
        self.stream.read(chunk)?;
        let frames = (chunk.len() / OUTPUT_CHANNELS as usize) as i64;
        let span = frames * 10_000_000 / OUTPUT_SAMPLE_RATE as i64;
        let elapsed = Instant::now().saturating_duration_since(self.origin).as_nanos() as i64 / 100;
        let measured = (elapsed - self.stream.latency_100ns() - span).max(0);
        let expected = self
            .anchor
            .map(|start| start + self.frames_since_anchor * 10_000_000 / OUTPUT_SAMPLE_RATE as i64);
        let timestamp = match expected {
            Some(expected) if (measured - expected).abs() < RESYNC_AFTER_100NS => expected,
            _ => {
                if self.anchor.is_some() {
                    log::debug!("Audio drifted; resyncing to the clock");
                }
                self.anchor = Some(measured);
                self.frames_since_anchor = 0;
                measured
            }
        };
        self.frames_since_anchor += frames;
        Ok(timestamp)
    }
}

enum Input {
    Device(DeviceInput),
    Programs(AppAudio),
}

impl Input {
    fn open(feed: &Feed, pulse: &Arc<Pulse>, origin: Instant) -> Result<Self> {
        let device = |device: Option<&str>, name: &str| {
            Stream::open(pulse, device, name, chunk_bytes())
                .map(|stream| Input::Device(DeviceInput { stream, origin, anchor: None, frames_since_anchor: 0 }))
        };
        match feed {
            Feed::Output(sink) => {
                let monitor = sink.as_ref().map_or_else(|| DEFAULT_MONITOR.to_string(), |sink| format!("{sink}.monitor"));
                device(Some(&monitor), "System audio")
            }
            Feed::Microphone(source) => device(source.as_deref(), "Microphone"),
            Feed::Programs(apps) => Ok(Input::Programs(AppAudio::connect(
                apps.clone(),
                origin,
                Duration::from_millis(CHUNK_MS as u64),
            )?)),
        }
    }

    fn next(&mut self, chunk: &mut [f32]) -> Result<i64> {
        match self {
            Input::Device(input) => input.next(chunk),
            Input::Programs(input) => input.next(chunk),
        }
    }
}

fn describe(source: &Source) -> String {
    let feed = match &source.feed {
        Feed::Output(None) => "the default output".to_string(),
        Feed::Output(Some(sink)) => format!("the output {sink}"),
        Feed::Microphone(None) => "the default microphone".to_string(),
        Feed::Microphone(Some(device)) => format!("the microphone {device}"),
        Feed::Programs(Apps::Only(pid)) => format!("only process {pid}"),
        Feed::Programs(Apps::AllBut(pid)) => format!("every program except process {pid}"),
        Feed::Programs(Apps::AllButExecutable(name)) => format!("every program except {name}"),
    };
    format!("{:?} audio from {feed} at {:.0}%", source.track, source.gain * 100.0)
}

impl AudioCapture {
    pub fn start(origin: Instant, window_seconds: f32, plan: &AudioPlan) -> Result<Self> {
        let pulse = Arc::new(Pulse::load()?);
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = mpsc::channel::<(usize, Result<()>)>();
        let mut pending = Vec::new();
        for (index, source) in plan.sources.iter().cloned().enumerate() {
            let (wire_tx, wire_rx) = mpsc::channel::<Wiring>();
            let (ready_tx, stop, pulse) = (ready_tx.clone(), stop.clone(), pulse.clone());
            let name = match source.track {
                Track::Microphone => "nrc-linux-mic",
                Track::Other => "nrc-linux-other",
                Track::Game => "nrc-linux-audio",
            };
            let feed = source.feed.clone();
            let track = source.track;
            let thread = std::thread::Builder::new().name(name.into()).spawn(move || {
                let input = Input::open(&feed, &pulse, origin);
                let input = match input {
                    Ok(input) => {
                        let _ = ready_tx.send((index, Ok(())));
                        input
                    }
                    Err(error) => {
                        let _ = ready_tx.send((index, Err(error)));
                        return;
                    }
                };
                drop(ready_tx);
                let Ok(wiring) = wire_rx.recv() else {
                    return;
                };
                if let Err(error) = record(input, wiring, &stop) {
                    log::warn!("Recording {track:?} audio stopped: {error:#}");
                }
            })?;
            pending.push((source, wire_tx, thread));
        }
        drop(ready_tx);

        let mut outcomes: Vec<Option<Result<()>>> = (0..pending.len()).map(|_| None).collect();
        for _ in 0..pending.len() {
            match ready_rx.recv_timeout(Duration::from_secs(10)) {
                Ok((index, outcome)) => outcomes[index] = Some(outcome),
                Err(_) => break,
            }
        }

        let mut live = Vec::new();
        let mut threads = Vec::new();
        for ((source, wire, thread), outcome) in pending.into_iter().zip(outcomes) {
            match outcome {
                Some(Ok(())) => live.push((source, wire)),
                Some(Err(error)) => log::warn!("Recording without {:?} audio: {error:#}", source.track),
                None => log::warn!("Recording without {:?} audio: it did not start in time", source.track),
            }
            threads.push(thread);
        }
        let capture_failed = |stop: &AtomicBool, threads: Vec<JoinHandle<()>>| {
            stop.store(true, Ordering::Relaxed);
            drop(threads);
        };
        if live.is_empty() {
            capture_failed(&stop, threads);
            bail!("no audio source could be recorded");
        }

        let (master, master_sink) = open_stem(MIX_LABEL, window_seconds)?;
        let mut stems = vec![master];
        let mut mixers = Vec::new();
        let tracks: Vec<Track> = live.iter().map(|(source, _)| source.track).collect();
        let mixer = |tracks: &[Track], sink: &Sink, mixers: &mut Vec<(Mixer, Sink)>| {
            (tracks.len() > 1).then(|| {
                let mixer = Mixer::new(OUTPUT_SAMPLE_RATE as u32, OUTPUT_CHANNELS as u16, tracks);
                mixers.push((mixer.clone(), sink.clone()));
                mixer
            })
        };
        let master_mixer = mixer(&tracks, &master_sink, &mut mixers);

        let game_tracks: Vec<Track> = tracks.iter().copied().filter(|track| *track != Track::Microphone).collect();
        let mut game_stem: Option<(Option<Mixer>, Sink)> = None;
        let mut microphone_stem: Option<Sink> = None;
        if tracks.contains(&Track::Microphone) && !game_tracks.is_empty() {
            let (stem, sink) = open_stem(GAME_LABEL, window_seconds)?;
            stems.push(stem);
            game_stem = Some((mixer(&game_tracks, &sink, &mut mixers), sink));
            let (stem, sink) = open_stem(MIC_LABEL, window_seconds)?;
            stems.push(stem);
            microphone_stem = Some(sink);
        }

        let route = |mixer: &Option<Mixer>, sink: &Sink, track: Track, gain: f32| match mixer {
            Some(mixer) => Destination::Mixed { mixer: mixer.clone(), track, sink: sink.clone(), gain },
            None => Destination::Direct { sink: sink.clone(), gain },
        };
        for (source, wire) in live {
            let mut destinations = vec![route(&master_mixer, &master_sink, source.track, source.gain)];
            let microphone = source.track == Track::Microphone;
            if microphone {
                if let Some(sink) = &microphone_stem {
                    destinations.push(Destination::Direct { sink: sink.clone(), gain: source.gain });
                }
            } else if let Some((mixer, sink)) = &game_stem {
                destinations.push(route(mixer, sink, source.track, source.gain));
            }
            let extras = match (microphone && plan.denoise, microphone && plan.mono) {
                (true, true) => " in mono with noise suppression",
                (true, false) => " with noise suppression",
                (false, true) => " in mono",
                (false, false) => "",
            };
            log::info!("Recording {}{extras}", describe(&source));
            let _ = wire.send(Wiring { destinations, mono: microphone && plan.mono, denoise: microphone && plan.denoise });
        }
        log::info!("Audio is written as {} track(s)", stems.len());
        Ok(Self { tap: AudioTap { stems, mixers }, stop, threads })
    }
}

impl Drop for AudioCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

fn record(mut input: Input, wiring: Wiring, stop: &AtomicBool) -> Result<()> {
    let mut chunk = vec![0f32; chunk_frames() * OUTPUT_CHANNELS as usize];
    let mut scratch = Vec::new();
    let mut denoiser = wiring.denoise.then(|| Denoiser::new(OUTPUT_CHANNELS as u16));
    while !stop.load(Ordering::Relaxed) {
        let timestamp = input.next(&mut chunk)?;
        if wiring.mono {
            fold_to_mono(&mut chunk, OUTPUT_CHANNELS as usize);
        }
        if let Some(denoiser) = denoiser.as_mut() {
            denoiser.process(&mut chunk);
        }
        for destination in &wiring.destinations {
            destination.accept(&chunk, timestamp, &mut scratch);
        }
    }
    Ok(())
}

fn dense_peaks(points: &[Peak], clip: &Clip) -> Vec<u8> {
    let step = (norisk_ipc::PEAK_STEP_MS as i64 * TIME_BASE_DEN as i64 / 1_000).max(1);
    let from = clip.playback_start_pts;
    let span = (clip.end_pts - from).max(0);
    let slots = ((span / step) + 1).clamp(0, 60 * 60 * 1_000 / norisk_ipc::PEAK_STEP_MS as i64) as usize;
    let mut out = vec![0u8; slots];
    for point in points {
        let slot = ((point.pts - from) / step).max(0) as usize;
        if let Some(cell) = out.get_mut(slot) {
            *cell = (*cell).max(point.value);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(microphone: bool) -> AudioPlan {
        let mut sources = vec![Source { track: Track::Game, feed: Feed::Output(None), gain: 1.0 }];
        if microphone {
            sources.push(Source { track: Track::Microphone, feed: Feed::Microphone(None), gain: 1.0 });
        }
        AudioPlan { sources, denoise: microphone, mono: microphone }
    }

    fn config(choice: AudioSourceChoice) -> CaptureConfig {
        CaptureConfig {
            capture_audio: true,
            audio_source: choice,
            game_volume: 80,
            other_volume: 50,
            ..CaptureConfig::default()
        }
    }

    #[test]
    fn plans_follow_the_chosen_audio_source() {
        let feeds = |config: &CaptureConfig, pid| {
            AudioPlan::from_config(config, pid)
                .map(|plan| plan.sources.into_iter().map(|s| (s.track, s.feed, s.gain)).collect::<Vec<_>>())
        };
        assert_eq!(
            feeds(&config(AudioSourceChoice::GameOnly), Some(7)),
            Some(vec![(Track::Game, Feed::Programs(Apps::Only(7)), 0.8)])
        );
        assert_eq!(
            feeds(&config(AudioSourceChoice::Both), Some(7)),
            Some(vec![
                (Track::Game, Feed::Programs(Apps::Only(7)), 0.8),
                (Track::Other, Feed::Programs(Apps::AllBut(7)), 0.5),
            ])
        );
        assert_eq!(
            feeds(&config(AudioSourceChoice::GameOnly), None),
            Some(vec![(Track::Game, Feed::Output(None), 0.5)])
        );
        let mut excluding = config(AudioSourceChoice::System);
        excluding.excluded_audio_executable = Some(" Discord ".into());
        assert_eq!(
            feeds(&excluding, Some(7)),
            Some(vec![(Track::Game, Feed::Programs(Apps::AllButExecutable("Discord".into())), 0.5)])
        );
        excluding.audio_device_id = Some("hdmi".into());
        assert_eq!(feeds(&excluding, Some(7)), Some(vec![(Track::Game, Feed::Output(Some("hdmi".into())), 0.5)]));
        let mut silent = config(AudioSourceChoice::Both);
        silent.capture_audio = false;
        assert_eq!(feeds(&silent, Some(7)), None);
    }

    #[test]
    #[ignore = "needs a running sound server"]
    fn records_game_and_other_programs_apart() {
        let plan = AudioPlan {
            sources: vec![
                Source { track: Track::Game, feed: Feed::Programs(Apps::Only(std::process::id())), gain: 1.0 },
                Source { track: Track::Other, feed: Feed::Programs(Apps::AllBut(std::process::id())), gain: 1.0 },
                Source { track: Track::Microphone, feed: Feed::Microphone(None), gain: 1.0 },
            ],
            denoise: false,
            mono: false,
        };
        let audio = AudioCapture::start(Instant::now(), 10.0, &plan).expect("audio threads");
        std::thread::sleep(std::time::Duration::from_secs(3));
        audio.tap.settle();
        let labels: Vec<_> = audio.tap.stems.iter().map(|stem| stem.label).collect();
        assert_eq!(labels, [MIX_LABEL, GAME_LABEL, MIC_LABEL]);
        for stem in &audio.tap.stems {
            let seconds = stem.ring.lock().unwrap().duration_seconds();
            assert!(seconds > 2.0, "the {} track holds only {seconds:.2}s", stem.label);
        }
    }

    #[test]
    #[ignore = "needs a running sound server"]
    fn records_the_default_monitor() {
        let audio = AudioCapture::start(Instant::now(), 10.0, &plan(false)).expect("audio threads");
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert_eq!(audio.tap.stems.len(), 1);
        let ring = audio.tap.stems[0].ring.lock().unwrap();
        assert!(ring.duration_seconds() > 1.5, "only {:.2}s of audio", ring.duration_seconds());
    }

    #[test]
    #[ignore = "needs a running sound server and a microphone"]
    fn records_system_audio_and_the_microphone_as_three_tracks() {
        let audio = AudioCapture::start(Instant::now(), 10.0, &plan(true)).expect("audio threads");
        std::thread::sleep(std::time::Duration::from_secs(3));
        audio.tap.settle();
        let labels: Vec<_> = audio.tap.stems.iter().map(|stem| stem.label).collect();
        assert_eq!(labels, [MIX_LABEL, GAME_LABEL, MIC_LABEL]);
        for stem in &audio.tap.stems {
            let seconds = stem.ring.lock().unwrap().duration_seconds();
            assert!(seconds > 2.0, "the {} track holds only {seconds:.2}s", stem.label);
        }
    }
}
