use crate::audio::{CaptureSink, PlaybackSource, SAMPLE_RATE};

const HALF_WIDTH: f64 = 16.0;
const PASSBAND: f64 = 0.92;
const PLAYBACK_BLOCK: usize = 480;

pub fn capture_at(rate: u32, mut sink: CaptureSink) -> CaptureSink {
    if rate == SAMPLE_RATE as u32 {
        return sink;
    }
    let mut resampler = Resampler::new(rate, SAMPLE_RATE as u32);
    let mut converted = Vec::new();
    Box::new(move |pcm| {
        resampler.push(pcm);
        converted.clear();
        converted.extend(resampler.by_ref());
        sink(&converted);
    })
}

pub fn playback_at(rate: u32, mut source: PlaybackSource) -> PlaybackSource {
    if rate == SAMPLE_RATE as u32 {
        return source;
    }
    let mut resampler = Resampler::new(SAMPLE_RATE as u32, rate);
    let mut block = [0i16; PLAYBACK_BLOCK];
    Box::new(move |out| {
        for slot in out {
            *slot = loop {
                if let Some(sample) = resampler.next() {
                    break sample;
                }
                source(&mut block);
                resampler.push(&block);
            };
        }
    })
}

struct Resampler {
    filters: Vec<Vec<f32>>,
    step: usize,
    phase: usize,
    position: usize,
    samples: Vec<f32>,
}

impl Resampler {
    fn new(from: u32, to: u32) -> Self {
        let divisor = greatest_common_divisor(from, to);
        let phases = (to / divisor) as usize;
        let bandwidth = (f64::from(to) / f64::from(from)).min(1.0);
        let half = (HALF_WIDTH / bandwidth).ceil();
        let filters = (0..phases).map(|phase| low_pass(half, bandwidth * PASSBAND, phase as f64 / phases as f64)).collect();
        Self { filters, step: (from / divisor) as usize, phase: 0, position: 0, samples: vec![0.0; half as usize - 1] }
    }

    fn push(&mut self, pcm: &[i16]) {
        let used = self.position.min(self.samples.len());
        self.samples.drain(..used);
        self.position -= used;
        self.samples.extend(pcm.iter().map(|&sample| f32::from(sample)));
    }
}

impl Iterator for Resampler {
    type Item = i16;

    fn next(&mut self) -> Option<i16> {
        let filter = &self.filters[self.phase];
        let window = self.samples.get(self.position..self.position + filter.len())?;
        let sample: f32 = window.iter().zip(filter).map(|(sample, weight)| sample * weight).sum();
        self.phase += self.step;
        self.position += self.phase / self.filters.len();
        self.phase %= self.filters.len();
        Some(sample.round() as i16)
    }
}

fn low_pass(half: f64, cutoff: f64, offset: f64) -> Vec<f32> {
    let weights: Vec<f64> = (0..2 * half as usize)
        .map(|tap| tap as f64 - (half - 1.0) - offset)
        .map(|distance| sinc(cutoff * distance) * hann(distance / half))
        .collect();
    let sum: f64 = weights.iter().sum();
    weights.into_iter().map(|weight| (weight / sum) as f32).collect()
}

fn sinc(x: f64) -> f64 {
    let angle = std::f64::consts::PI * x;
    if angle == 0.0 {
        1.0
    } else {
        angle.sin() / angle
    }
}

fn hann(x: f64) -> f64 {
    0.5 + 0.5 * (std::f64::consts::PI * x.clamp(-1.0, 1.0)).cos()
}

fn greatest_common_divisor(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        greatest_common_divisor(b, a % b)
    }
}
