use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

use nnnoiseless::DenoiseState;
use uuid::Uuid;

use crate::codec::{Decoder, Encoder};
use crate::jitter::{Frame, JitterBuffer};

pub use crate::codec::{FRAME_SAMPLES, SAMPLE_RATE};

const JITTER_DEPTH: usize = 3;
const JITTER_CAPACITY: usize = 50;
pub const DEFAULT_THRESHOLD_DB: f32 = -41.0;
pub const SILENCE_DB: f32 = -100.0;
const LOOPBACK_CAPACITY: usize = FRAME_SAMPLES * 10;
const HANGOVER_FRAMES: u32 = 15;
const DENOISE_FRAME: usize = DenoiseState::FRAME_SIZE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransmitMode {
    Voice,
    PushToTalk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug)]
pub struct AudioError(pub String);

impl std::fmt::Display for AudioError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AudioError {}

pub type CaptureSink = Box<dyn FnMut(&[i16]) + Send>;
pub type PlaybackSource = Box<dyn FnMut(&mut [i16]) + Send>;

pub type FailureHook = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioStarted {
    pub microphone: bool,
}

pub trait AudioIo {
    fn start(&mut self, capture: CaptureSink, playback: PlaybackSource) -> Result<AudioStarted, AudioError>;
    fn stop(&mut self);
}

pub struct AudioControls {
    muted: AtomicBool,
    deafened: AtomicBool,
    push_to_talk: AtomicBool,
    mode: AtomicU8,
    noise_suppression: AtomicBool,
    transmitting: AtomicBool,
    input_gain: AtomicU32,
    output_gain: AtomicU32,
    threshold_db: AtomicU32,
    level_db: AtomicU32,
}

fn load_f32(v: &AtomicU32) -> f32 {
    f32::from_bits(v.load(Ordering::Relaxed))
}

fn store_f32(v: &AtomicU32, value: f32) {
    v.store(value.to_bits(), Ordering::Relaxed);
}

impl AudioControls {
    fn new() -> Self {
        Self {
            muted: AtomicBool::new(false),
            deafened: AtomicBool::new(false),
            push_to_talk: AtomicBool::new(false),
            mode: AtomicU8::new(0),
            noise_suppression: AtomicBool::new(true),
            transmitting: AtomicBool::new(false),
            input_gain: AtomicU32::new(1.0f32.to_bits()),
            output_gain: AtomicU32::new(1.0f32.to_bits()),
            threshold_db: AtomicU32::new(DEFAULT_THRESHOLD_DB.to_bits()),
            level_db: AtomicU32::new(SILENCE_DB.to_bits()),
        }
    }

    pub fn set_muted(&self, v: bool) {
        self.muted.store(v, Ordering::Relaxed);
    }
    pub fn set_deafened(&self, v: bool) {
        self.deafened.store(v, Ordering::Relaxed);
    }
    pub fn set_push_to_talk(&self, pressed: bool) {
        self.push_to_talk.store(pressed, Ordering::Relaxed);
    }
    pub fn set_mode(&self, mode: TransmitMode) {
        self.mode.store(u8::from(mode == TransmitMode::PushToTalk), Ordering::Relaxed);
    }
    pub fn set_noise_suppression(&self, v: bool) {
        self.noise_suppression.store(v, Ordering::Relaxed);
    }
    pub fn set_input_gain(&self, gain: f32) {
        store_f32(&self.input_gain, gain.max(0.0));
    }
    pub fn set_output_gain(&self, gain: f32) {
        store_f32(&self.output_gain, gain.max(0.0));
    }
    pub fn set_threshold_db(&self, db: f32) {
        store_f32(&self.threshold_db, db);
    }
    pub fn level_db(&self) -> f32 {
        load_f32(&self.level_db)
    }
    pub fn threshold_db(&self) -> f32 {
        load_f32(&self.threshold_db)
    }
    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }
    pub fn is_deafened(&self) -> bool {
        self.deafened.load(Ordering::Relaxed)
    }
    pub fn is_transmitting(&self) -> bool {
        self.transmitting.load(Ordering::Relaxed)
    }
    pub fn mode(&self) -> TransmitMode {
        if self.mode.load(Ordering::Relaxed) == 1 {
            TransmitMode::PushToTalk
        } else {
            TransmitMode::Voice
        }
    }
}

struct Denoiser {
    state: Box<DenoiseState<'static>>,
    input: [f32; DENOISE_FRAME],
    output: [f32; DENOISE_FRAME],
}

impl Denoiser {
    fn new() -> Self {
        Self { state: DenoiseState::new(), input: [0.0; DENOISE_FRAME], output: [0.0; DENOISE_FRAME] }
    }

    fn process(&mut self, frame: &mut [i16]) {
        for chunk in frame.chunks_mut(DENOISE_FRAME) {
            for (slot, sample) in self.input.iter_mut().zip(chunk.iter()) {
                *slot = f32::from(*sample);
            }
            self.state.process_frame(&mut self.output, &self.input);
            for (sample, value) in chunk.iter_mut().zip(self.output.iter()) {
                *sample = value.clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            }
        }
    }
}

struct Processor {
    denoiser: Denoiser,
    pending: Vec<i16>,
    hangover: u32,
}

impl Processor {
    fn new() -> Self {
        Self { denoiser: Denoiser::new(), pending: Vec::with_capacity(FRAME_SAMPLES * 2), hangover: 0 }
    }

    fn process(&mut self, controls: &AudioControls, pcm: &[i16], mut each: impl FnMut(&[i16; FRAME_SAMPLES], bool)) {
        self.pending.extend_from_slice(pcm);
        let mut frame = [0i16; FRAME_SAMPLES];
        while self.pending.len() >= FRAME_SAMPLES {
            frame.copy_from_slice(&self.pending[..FRAME_SAMPLES]);
            self.pending.drain(..FRAME_SAMPLES);
            scale(&mut frame, load_f32(&controls.input_gain));
            if controls.noise_suppression.load(Ordering::Relaxed) {
                self.denoiser.process(&mut frame);
            }
            let level = level_db(&frame);
            store_f32(&controls.level_db, level);
            if level >= controls.threshold_db() {
                self.hangover = HANGOVER_FRAMES;
            }
            let voice = self.hangover > 0;
            self.hangover = self.hangover.saturating_sub(1);
            each(&frame, voice);
        }
    }
}

pub struct MicTest {
    controls: Arc<AudioControls>,
    processor: Processor,
    loopback: VecDeque<i16>,
}

impl Default for MicTest {
    fn default() -> Self {
        Self::new()
    }
}

impl MicTest {
    pub fn new() -> Self {
        Self { controls: Arc::new(AudioControls::new()), processor: Processor::new(), loopback: VecDeque::new() }
    }

    pub fn controls(&self) -> Arc<AudioControls> {
        self.controls.clone()
    }

    pub fn capture(&mut self, pcm: &[i16]) {
        let loopback = &mut self.loopback;
        self.processor.process(&self.controls, pcm, |frame, voice| {
            if voice {
                loopback.extend(frame.iter());
            } else {
                loopback.extend(std::iter::repeat_n(0, FRAME_SAMPLES));
            }
        });
        let excess = self.loopback.len().saturating_sub(LOOPBACK_CAPACITY);
        self.loopback.drain(..excess);
    }

    pub fn render(&mut self, out: &mut [i16]) {
        out.fill(0);
        let available = out.len().min(self.loopback.len());
        for (slot, sample) in out.iter_mut().zip(self.loopback.drain(..available)) {
            *slot = sample;
        }
        scale(out, load_f32(&self.controls.output_gain));
    }
}

struct Speaker {
    jitter: JitterBuffer,
    decoder: Decoder,
    pcm: VecDeque<i16>,
}

pub struct VoiceEngine {
    controls: Arc<AudioControls>,
    encoder: Encoder,
    processor: Processor,
    speakers: HashMap<Uuid, Speaker>,
    peer_gains: HashMap<Uuid, f32>,
}

impl Default for VoiceEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceEngine {
    pub fn new() -> Self {
        Self {
            controls: Arc::new(AudioControls::new()),
            encoder: Encoder::new().expect("opus encoder with fixed valid parameters"),
            processor: Processor::new(),
            speakers: HashMap::new(),
            peer_gains: HashMap::new(),
        }
    }

    pub fn controls(&self) -> Arc<AudioControls> {
        self.controls.clone()
    }

    pub fn capture(&mut self, pcm: &[i16]) -> Vec<Vec<u8>> {
        let (controls, encoder) = (&self.controls, &mut self.encoder);
        let mut packets = Vec::new();
        self.processor.process(controls, pcm, |frame, voice| {
            let send = !controls.is_muted()
                && match controls.mode() {
                    TransmitMode::PushToTalk => controls.push_to_talk.load(Ordering::Relaxed),
                    TransmitMode::Voice => voice,
                };
            controls.transmitting.store(send, Ordering::Relaxed);
            if send {
                match encoder.encode(frame) {
                    Ok(packet) => packets.push(packet),
                    Err(e) => log::warn!("[Voice] Opus encode failed: {e}"),
                }
            }
        });
        packets
    }

    pub fn receive(&mut self, sender: Uuid, seq: i64, opus: Vec<u8>) {
        if self.controls.is_deafened() {
            return;
        }
        let speaker = match self.speakers.entry(sender) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => match Decoder::new() {
                Ok(decoder) => e.insert(Speaker { jitter: JitterBuffer::new(JITTER_DEPTH, JITTER_CAPACITY), decoder, pcm: VecDeque::new() }),
                Err(err) => {
                    log::warn!("[Voice] Opus decoder failed: {err}");
                    return;
                }
            },
        };
        speaker.jitter.push(seq, opus);
    }

    pub fn speakers(&self) -> Vec<Uuid> {
        self.speakers.keys().copied().collect()
    }

    pub fn remove_speaker(&mut self, sender: Uuid) {
        self.speakers.remove(&sender);
    }

    pub fn set_peer_gain(&mut self, peer: Uuid, gain: f32) {
        let gain = gain.max(0.0);
        if gain == 1.0 {
            self.peer_gains.remove(&peer);
        } else {
            self.peer_gains.insert(peer, gain);
        }
    }

    pub fn render(&mut self, out: &mut [i16]) {
        out.fill(0);
        if self.controls.is_deafened() {
            self.speakers.values_mut().for_each(|s| s.pcm.clear());
            return;
        }
        for (peer, speaker) in self.speakers.iter_mut() {
            let gain = self.peer_gains.get(peer).copied().unwrap_or(1.0);
            while speaker.pcm.len() < out.len() {
                let decoded = match speaker.jitter.pop() {
                    Some(Frame::Audio(packet)) => speaker.decoder.decode(Some(&packet)),
                    Some(Frame::Lost) => speaker.decoder.decode(None),
                    None => break,
                };
                match decoded {
                    Ok(pcm) => speaker.pcm.extend(pcm),
                    Err(e) => log::debug!("[Voice] Opus decode failed: {e}"),
                }
            }
            let available = out.len().min(speaker.pcm.len());
            for (slot, sample) in out.iter_mut().zip(speaker.pcm.drain(..available)) {
                *slot = slot.saturating_add(scaled(sample, gain));
            }
        }
        scale(out, load_f32(&self.controls.output_gain));
    }
}

fn scale(pcm: &mut [i16], gain: f32) {
    if gain == 1.0 {
        return;
    }
    for sample in pcm.iter_mut() {
        *sample = scaled(*sample, gain);
    }
}

fn scaled(sample: i16, gain: f32) -> i16 {
    (f32::from(sample) * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

pub fn level_db(frame: &[i16]) -> f32 {
    let sum: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    let rms = (sum / frame.len().max(1) as f64).sqrt();
    if rms <= 0.0 {
        return SILENCE_DB;
    }
    ((20.0 * (rms / 32768.0).log10()) as f32).max(SILENCE_DB)
}
