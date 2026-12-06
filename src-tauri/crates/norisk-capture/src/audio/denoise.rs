use std::collections::VecDeque;

use nnnoiseless::DenoiseState;

pub const FRAME: usize = DenoiseState::FRAME_SIZE;
const SAMPLE_RATE: u32 = 48_000;
const SCALE: f32 = 32768.0;

pub fn works_at(sample_rate: u32) -> bool {
    let works = sample_rate == SAMPLE_RATE;
    if !works {
        log::warn!("Noise suppression needs a {SAMPLE_RATE} Hz microphone, this one runs at {sample_rate} Hz, so it is recorded without");
    }
    works
}

pub struct Denoiser {
    channels: usize,
    states: Vec<Box<DenoiseState<'static>>>,
    waiting: Vec<VecDeque<f32>>,
    cleaned: Vec<VecDeque<f32>>,
}

impl Denoiser {
    pub fn new(channels: u16) -> Self {
        let channels = channels.max(1) as usize;
        Self {
            channels,
            states: (0..channels).map(|_| DenoiseState::new()).collect(),
            waiting: vec![VecDeque::new(); channels],
            cleaned: vec![VecDeque::from(vec![0.0; FRAME]); channels],
        }
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if samples.is_empty() || samples.len() % self.channels != 0 {
            return;
        }

        for (index, sample) in samples.iter().enumerate() {
            self.waiting[index % self.channels].push_back(*sample * SCALE);
        }

        let mut input = [0.0f32; FRAME];
        let mut output = [0.0f32; FRAME];
        for channel in 0..self.channels {
            while self.waiting[channel].len() >= FRAME {
                for slot in input.iter_mut() {
                    *slot = self.waiting[channel].pop_front().unwrap_or(0.0);
                }
                self.states[channel].process_frame(&mut output, &input);
                self.cleaned[channel].extend(output.iter().copied());
            }
        }

        for (index, sample) in samples.iter_mut().enumerate() {
            let channel = index % self.channels;
            let value = self.cleaned[channel].pop_front().unwrap_or(0.0);
            *sample = (value / SCALE).clamp(-1.0, 1.0);
        }
    }
}
