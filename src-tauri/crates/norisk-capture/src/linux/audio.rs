use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use anyhow::{anyhow, bail, Result};

use super::TIME_BASE_DEN;
use crate::audio::encoder::{DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::audio::{AudioEncoder, AudioFormat, MIX_LABEL};
use crate::buffer::{AudioRing, Clip, Peak, PeakRing};

const LIBRARY: &CStr = c"libpulse-simple.so.0";
const MONITOR: &CStr = c"@DEFAULT_MONITOR@";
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

struct Stream<'a> {
    pulse: &'a Pulse,
    handle: *mut c_void,
}

impl<'a> Stream<'a> {
    fn open_monitor(pulse: &'a Pulse, chunk_bytes: u32) -> Result<Self> {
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
        let app = CString::new("NoRisk Clips").unwrap_or_default();
        let stream = CString::new("System audio").unwrap_or_default();
        let mut error = 0;
        let handle = unsafe {
            (pulse.new)(
                std::ptr::null(),
                app.as_ptr(),
                PA_STREAM_RECORD,
                MONITOR.as_ptr(),
                stream.as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut error,
            )
        };
        if handle.is_null() {
            bail!("the sound server refused the system audio stream: {}", pulse.describe(error));
        }
        Ok(Self { pulse, handle })
    }

    fn read(&self, buffer: &mut [f32]) -> Result<()> {
        let mut error = 0;
        let rc = unsafe {
            (self.pulse.read)(self.handle, buffer.as_mut_ptr().cast(), std::mem::size_of_val(buffer), &mut error)
        };
        if rc < 0 {
            bail!("reading system audio failed: {}", self.pulse.describe(error));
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

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        unsafe {
            (self.pulse.free)(self.handle);
        }
    }
}

#[derive(Clone)]
pub struct AudioTap {
    ring: Arc<Mutex<AudioRing>>,
    peaks: Arc<Mutex<PeakRing>>,
    extradata: Arc<Mutex<Vec<u8>>>,
}

impl AudioTap {
    fn new(window_seconds: f32) -> Self {
        Self {
            ring: Arc::new(Mutex::new(AudioRing::new(window_seconds, TIME_BASE_DEN as i64))),
            peaks: Arc::new(Mutex::new(PeakRing::new(
                window_seconds,
                TIME_BASE_DEN as i64,
                OUTPUT_SAMPLE_RATE as u32,
                OUTPUT_CHANNELS as u16,
            ))),
            extradata: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn cut(&self, clip: &Clip) -> (Vec<crate::writer::AudioTrack>, Vec<norisk_ipc::ClipAudioTrack>) {
        let packets = self.ring.lock().unwrap_or_else(|e| e.into_inner()).extract(clip.start_pts, clip.end_pts);
        let extradata = self.extradata.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if packets.is_empty() || extradata.is_empty() {
            log::warn!("No system audio covered the clip");
            return (Vec::new(), Vec::new());
        }
        let peaks = {
            let ring = self.peaks.lock().unwrap_or_else(|e| e.into_inner());
            dense_peaks(&ring.extract(clip.playback_start_pts, clip.end_pts), clip)
        };
        (
            vec![crate::writer::AudioTrack {
                sample_rate: OUTPUT_SAMPLE_RATE as u32,
                channels: OUTPUT_CHANNELS as u32,
                extradata,
                packets,
                label: MIX_LABEL.to_string(),
            }],
            vec![norisk_ipc::ClipAudioTrack { label: MIX_LABEL.to_string(), stream: 0, adjustable: false, peaks }],
        )
    }
}

pub struct SystemAudio {
    pub tap: AudioTap,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl SystemAudio {
    pub fn start(origin: Instant, window_seconds: f32) -> Result<Self> {
        let tap = AudioTap::new(window_seconds);
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let (tap, stop) = (tap.clone(), stop.clone());
            std::thread::Builder::new().name("nrc-linux-audio".into()).spawn(move || {
                if let Err(error) = record(origin, &tap, &stop) {
                    log::warn!("Recording without system audio: {error:#}");
                }
            })?
        };
        Ok(Self { tap, stop, thread: Some(thread) })
    }
}

impl Drop for SystemAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn record(origin: Instant, tap: &AudioTap, stop: &AtomicBool) -> Result<()> {
    let format = AudioFormat { sample_rate: OUTPUT_SAMPLE_RATE as u32, channels: OUTPUT_CHANNELS as u16 };
    let frames = (OUTPUT_SAMPLE_RATE as u32 * CHUNK_MS / 1_000) as usize;
    let mut chunk = vec![0f32; frames * OUTPUT_CHANNELS as usize];
    let chunk_100ns = CHUNK_MS as i64 * 10_000;

    let pulse = Pulse::load()?;
    let stream = Stream::open_monitor(&pulse, std::mem::size_of_val(chunk.as_slice()) as u32)?;
    let mut encoder = AudioEncoder::open(format, DEFAULT_BITRATE)?;
    *tap.extradata.lock().unwrap_or_else(|e| e.into_inner()) = encoder.extradata();
    log::info!("Recording system audio from the default output");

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
                    log::debug!("System audio drifted; resyncing to the clock");
                }
                anchor = Some(measured);
                frames_since_anchor = 0;
                measured
            }
        };
        frames_since_anchor += frames as i64;

        tap.peaks.lock().unwrap_or_else(|e| e.into_inner()).push(&chunk, timestamp);
        let packets = encoder.push(&chunk, timestamp)?;
        if !packets.is_empty() {
            let mut ring = tap.ring.lock().unwrap_or_else(|e| e.into_inner());
            for packet in packets {
                ring.push(packet);
            }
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

    #[test]
    #[ignore = "needs a running sound server"]
    fn records_the_default_monitor() {
        let audio = SystemAudio::start(Instant::now(), 10.0).expect("audio thread");
        std::thread::sleep(std::time::Duration::from_secs(2));
        let ring = audio.tap.ring.lock().unwrap();
        assert!(!audio.tap.extradata.lock().unwrap().is_empty());
        assert!(ring.duration_seconds() > 1.5, "only {:.2}s of audio", ring.duration_seconds());
    }
}
