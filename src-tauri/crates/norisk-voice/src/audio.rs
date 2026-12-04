use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use nnnoiseless::DenoiseState;
use uuid::Uuid;

use crate::codec::{Decoder, Encoder};
use crate::jitter::{Frame, JitterBuffer};

pub use crate::codec::{FRAME_SAMPLES, SAMPLE_RATE};

const JITTER_DEPTH: usize = 3;
const JITTER_CAPACITY: usize = 50;
const VOICE_THRESHOLD: f64 = 300.0;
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

pub trait AudioIo {
    fn start(&mut self, capture: CaptureSink, playback: PlaybackSource) -> Result<(), AudioError>;
    fn stop(&mut self);
}

pub struct AudioControls {
    muted: AtomicBool,
    deafened: AtomicBool,
    push_to_talk: AtomicBool,
    mode: AtomicU8,
    noise_suppression: AtomicBool,
    transmitting: AtomicBool,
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

struct Speaker {
    jitter: JitterBuffer,
    decoder: Decoder,
    pcm: VecDeque<i16>,
}

pub struct VoiceEngine {
    controls: Arc<AudioControls>,
    encoder: Encoder,
    denoiser: Denoiser,
    pending: Vec<i16>,
    hangover: u32,
    speakers: HashMap<Uuid, Speaker>,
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
            denoiser: Denoiser::new(),
            pending: Vec::with_capacity(FRAME_SAMPLES * 2),
            hangover: 0,
            speakers: HashMap::new(),
        }
    }

    pub fn controls(&self) -> Arc<AudioControls> {
        self.controls.clone()
    }

    pub fn capture(&mut self, pcm: &[i16]) -> Vec<Vec<u8>> {
        self.pending.extend_from_slice(pcm);
        let mut packets = Vec::new();
        let mut frame = [0i16; FRAME_SAMPLES];
        while self.pending.len() >= FRAME_SAMPLES {
            frame.copy_from_slice(&self.pending[..FRAME_SAMPLES]);
            self.pending.drain(..FRAME_SAMPLES);
            if self.controls.noise_suppression.load(Ordering::Relaxed) {
                self.denoiser.process(&mut frame);
            }
            if !self.should_send(&frame) {
                continue;
            }
            match self.encoder.encode(&frame) {
                Ok(packet) => packets.push(packet),
                Err(e) => log::warn!("[Voice] Opus encode failed: {e}"),
            }
        }
        packets
    }

    fn should_send(&mut self, frame: &[i16]) -> bool {
        let c = &self.controls;
        let send = !c.is_muted()
            && match c.mode() {
                TransmitMode::PushToTalk => c.push_to_talk.load(Ordering::Relaxed),
                TransmitMode::Voice => {
                    if rms(frame) >= VOICE_THRESHOLD {
                        self.hangover = HANGOVER_FRAMES;
                    }
                    let open = self.hangover > 0;
                    self.hangover = self.hangover.saturating_sub(1);
                    open
                }
            };
        c.transmitting.store(send, Ordering::Relaxed);
        send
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

    pub fn render(&mut self, out: &mut [i16]) {
        out.fill(0);
        if self.controls.is_deafened() {
            self.speakers.values_mut().for_each(|s| s.pcm.clear());
            return;
        }
        for speaker in self.speakers.values_mut() {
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
                *slot = slot.saturating_add(sample);
            }
        }
    }
}

fn rms(frame: &[i16]) -> f64 {
    let sum: f64 = frame.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
    (sum / frame.len().max(1) as f64).sqrt()
}
