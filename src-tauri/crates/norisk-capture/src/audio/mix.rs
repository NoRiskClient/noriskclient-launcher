use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Game = 0,
    Other = 1,
    Microphone = 2,
}

const TRACKS: usize = 3;

pub const HOLD_100NS: i64 = 2_000_000;

pub fn fold_to_mono(samples: &mut [f32], channels: usize) {
    if channels < 2 {
        return;
    }
    for frame in samples.chunks_exact_mut(channels) {
        let average = frame.iter().sum::<f32>() / channels as f32;
        frame.fill(average);
    }
}

pub fn apply_gain(samples: &[f32], gain: f32, out: &mut Vec<f32>) {
    out.clear();
    out.reserve(samples.len());
    out.extend(samples.iter().map(|s| (s * gain).clamp(-1.0, 1.0)));
}

#[derive(Debug, Clone, PartialEq)]
pub struct MixedBlock {
    pub samples: Vec<f32>,
    pub timestamp_100ns: i64,
}

#[derive(Clone)]
pub struct Mixer {
    inner: Arc<Mutex<State>>,
}

struct State {
    sample_rate: u32,
    channels: usize,
    base: Option<i64>,
    buffer: Vec<f32>,
    filled: [usize; TRACKS],
    expected: [bool; TRACKS],
}

impl Mixer {
    pub fn new(sample_rate: u32, channels: u16, tracks: &[Track]) -> Self {
        let mut expected = [false; TRACKS];
        for track in tracks {
            expected[*track as usize] = true;
        }

        Self {
            inner: Arc::new(Mutex::new(State {
                sample_rate: sample_rate.max(1),
                channels: channels.max(1) as usize,
                base: None,
                buffer: Vec::new(),
                filled: [0; TRACKS],
                expected,
            })),
        }
    }

    pub fn push(
        &self,
        track: Track,
        samples: &[f32],
        timestamp_100ns: i64,
        gain: f32,
    ) -> Vec<MixedBlock> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.write(track, samples, timestamp_100ns, gain);
        state.take_complete()
    }

    pub fn span_100ns(&self, samples: usize) -> i64 {
        let state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (samples / state.channels) as i64 * 10_000_000 / state.sample_rate as i64
    }

    pub fn flush(&self) -> Vec<MixedBlock> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.take_all()
    }

    pub fn settle(&self) -> Vec<MixedBlock> {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let frames = state.settled_frames();
        if frames == 0 {
            return Vec::new();
        }
        state.take(frames)
    }
}

impl State {
    fn frames_per_100ns(&self, span: i64) -> i64 {
        span.saturating_mul(self.sample_rate as i64) / 10_000_000
    }

    fn write(&mut self, track: Track, samples: &[f32], timestamp_100ns: i64, gain: f32) {
        if samples.is_empty() {
            return;
        }

        let base = *self.base.get_or_insert(timestamp_100ns);
        let offset = self.frames_per_100ns(timestamp_100ns - base);
        let (offset, samples) = if offset < 0 {
            let late = (-offset) as usize * self.channels;
            if late >= samples.len() {
                log::debug!("Discarding {track:?} audio from before the mix window");
                return;
            }
            (0, &samples[late..])
        } else {
            (offset, samples)
        };

        let start = offset as usize * self.channels;
        let end = start + samples.len();
        if self.buffer.len() < end {
            self.buffer.resize(end, 0.0);
        }

        for (slot, sample) in self.buffer[start..end].iter_mut().zip(samples) {
            *slot += sample * gain;
        }

        let index = track as usize;
        self.filled[index] = self.filled[index].max(end / self.channels);
    }

    fn settled_frames(&self) -> usize {
        self.expected
            .iter()
            .enumerate()
            .filter(|(_, expected)| **expected)
            .map(|(index, _)| self.filled[index])
            .min()
            .unwrap_or(0)
    }

    fn complete_frames(&self) -> usize {
        let hold = self.frames_per_100ns(HOLD_100NS).max(0) as usize;
        self.settled_frames().saturating_sub(hold)
    }

    fn take_complete(&mut self) -> Vec<MixedBlock> {
        let frames = self.complete_frames();
        if frames == 0 {
            return Vec::new();
        }
        self.take(frames)
    }

    fn take_all(&mut self) -> Vec<MixedBlock> {
        let frames = self.buffer.len() / self.channels;
        if frames == 0 {
            return Vec::new();
        }
        self.take(frames)
    }

    fn take(&mut self, frames: usize) -> Vec<MixedBlock> {
        let Some(base) = self.base else {
            return Vec::new();
        };

        let count = (frames * self.channels).min(self.buffer.len());
        let mut samples: Vec<f32> = self.buffer.drain(..count).collect();
        for sample in &mut samples {
            *sample = sample.clamp(-1.0, 1.0);
        }

        let taken = count / self.channels;
        self.base = Some(base + taken as i64 * 10_000_000 / self.sample_rate as i64);
        for filled in &mut self.filled {
            *filled = filled.saturating_sub(taken);
        }

        vec![MixedBlock {
            samples,
            timestamp_100ns: base,
        }]
    }
}
