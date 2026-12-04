use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{anyhow, bail, Context, Result};
use norisk_ipc::CaptureConfig;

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
pub struct Source {
    pub device: Option<String>,
    pub gain: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlan {
    pub system: Option<Source>,
    pub microphone: Option<Source>,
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
    pub fn from_config(config: &CaptureConfig) -> Option<Self> {
        config.capture_audio.then(|| Self {
            system: Some(Source {
                device: chosen(config.audio_device_id.as_deref()).map(|sink| format!("{sink}.monitor")),
                gain: gain(config.other_volume),
            }),
            microphone: config.capture_microphone.then(|| Source {
                device: chosen(config.microphone_device_id.as_deref()),
                gain: gain(config.microphone_volume),
            }),
            denoise: config.microphone_denoise,
            mono: config.microphone_mono,
        })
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

struct Opened {
    track: Track,
    stream: Stream,
    gain: f32,
}

fn chunk_frames() -> usize {
    (OUTPUT_SAMPLE_RATE as u32 * CHUNK_MS / 1_000) as usize
}

impl AudioCapture {
    pub fn start(origin: Instant, window_seconds: f32, plan: &AudioPlan) -> Result<Self> {
        let pulse = Arc::new(Pulse::load()?);
        let chunk_bytes = (chunk_frames() * OUTPUT_CHANNELS as usize * std::mem::size_of::<f32>()) as u32;
        let mut opened = Vec::new();
        if let Some(system) = &plan.system {
            let device = system.device.as_deref().unwrap_or(DEFAULT_MONITOR);
            let stream = Stream::open(&pulse, Some(device), "System audio", chunk_bytes)
                .with_context(|| format!("could not record {device}"))?;
            log::info!("Recording system audio from {device} at {:.0}%", system.gain * 100.0);
            opened.push(Opened { track: Track::Game, stream, gain: system.gain });
        }
        if let Some(microphone) = &plan.microphone {
            match Stream::open(&pulse, microphone.device.as_deref(), "Microphone", chunk_bytes) {
                Ok(stream) => {
                    log::info!(
                        "Recording the microphone {} at {:.0}%{}{}",
                        microphone.device.as_deref().unwrap_or("(default)"),
                        microphone.gain * 100.0,
                        if plan.mono { " in mono" } else { "" },
                        if plan.denoise { " with noise suppression" } else { "" }
                    );
                    opened.push(Opened { track: Track::Microphone, stream, gain: microphone.gain });
                }
                Err(error) => log::warn!("Recording without the microphone: {error:#}"),
            }
        }
        if opened.is_empty() {
            bail!("no audio source to record");
        }

        let (master, master_sink) = open_stem(MIX_LABEL, window_seconds)?;
        let mut stems = vec![master];
        let mut mixers = Vec::new();
        let tracks: Vec<Track> = opened.iter().map(|source| source.track).collect();
        let master_mixer = (opened.len() > 1).then(|| {
            let mixer = Mixer::new(OUTPUT_SAMPLE_RATE as u32, OUTPUT_CHANNELS as u16, &tracks);
            mixers.push((mixer.clone(), master_sink.clone()));
            mixer
        });

        let stop = Arc::new(AtomicBool::new(false));
        let mut threads = Vec::new();
        for source in opened {
            let mut destinations = vec![match &master_mixer {
                Some(mixer) => Destination::Mixed {
                    mixer: mixer.clone(),
                    track: source.track,
                    sink: master_sink.clone(),
                    gain: source.gain,
                },
                None => Destination::Direct { sink: master_sink.clone(), gain: source.gain },
            }];
            if master_mixer.is_some() {
                let label = if source.track == Track::Microphone { MIC_LABEL } else { GAME_LABEL };
                let (stem, sink) = open_stem(label, window_seconds)?;
                stems.push(stem);
                destinations.push(Destination::Direct { sink, gain: source.gain });
            }
            let is_microphone = source.track == Track::Microphone;
            let cleanup = Cleanup {
                mono: is_microphone && plan.mono,
                denoiser: (is_microphone && plan.denoise).then(|| Denoiser::new(OUTPUT_CHANNELS as u16)),
            };
            let stop = stop.clone();
            let name = if is_microphone { "nrc-linux-mic" } else { "nrc-linux-audio" };
            threads.push(std::thread::Builder::new().name(name.into()).spawn(move || {
                if let Err(error) = record(origin, source.stream, cleanup, &destinations, &stop) {
                    log::warn!("Recording {:?} audio stopped: {error:#}", source.track);
                }
            })?);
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

struct Cleanup {
    mono: bool,
    denoiser: Option<Denoiser>,
}

impl Cleanup {
    fn apply(&mut self, samples: &mut [f32]) {
        if self.mono {
            fold_to_mono(samples, OUTPUT_CHANNELS as usize);
        }
        if let Some(denoiser) = self.denoiser.as_mut() {
            denoiser.process(samples);
        }
    }
}

fn record(
    origin: Instant,
    stream: Stream,
    mut cleanup: Cleanup,
    destinations: &[Destination],
    stop: &AtomicBool,
) -> Result<()> {
    let frames = chunk_frames();
    let mut chunk = vec![0f32; frames * OUTPUT_CHANNELS as usize];
    let mut scratch = Vec::new();
    let chunk_100ns = CHUNK_MS as i64 * 10_000;
    let mut anchor: Option<i64> = None;
    let mut frames_since_anchor = 0i64;

    while !stop.load(Ordering::Relaxed) {
        stream.read(&mut chunk)?;
        let elapsed = Instant::now().saturating_duration_since(origin).as_nanos() as i64 / 100;
        let measured = (elapsed - stream.latency_100ns() - chunk_100ns).max(0);
        let expected = anchor.map(|start| start + frames_since_anchor * 10_000_000 / OUTPUT_SAMPLE_RATE as i64);
        let timestamp = match expected {
            Some(expected) if (measured - expected).abs() < RESYNC_AFTER_100NS => expected,
            _ => {
                if anchor.is_some() {
                    log::debug!("Audio drifted; resyncing to the clock");
                }
                anchor = Some(measured);
                frames_since_anchor = 0;
                measured
            }
        };
        frames_since_anchor += frames as i64;

        cleanup.apply(&mut chunk);
        for destination in destinations {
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
        AudioPlan {
            system: Some(Source { device: None, gain: 1.0 }),
            microphone: microphone.then(|| Source { device: None, gain: 1.0 }),
            denoise: microphone,
            mono: microphone,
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
