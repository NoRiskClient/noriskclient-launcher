
use std::collections::VecDeque;

pub const POINT_MS: i64 = 20;

pub const SECOND_100NS: i64 = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Peak {
    pub pts: i64,
    pub value: u8,
}

pub struct PeakRing {
    points: VecDeque<Peak>,
    window_ticks: i64,
    time_base_den: i64,
    sample_rate: u32,
    channels: usize,
    open: Option<Open>,
}

#[derive(Debug, Clone, Copy)]
struct Open {
    pts: i64,
    frames: usize,
    peak: f32,
}

impl PeakRing {
    pub fn new(window_seconds: f32, time_base_den: i64, sample_rate: u32, channels: u16) -> Self {
        let window = (window_seconds.max(0.0) as f64 * time_base_den as f64) as i64;
        Self {
            points: VecDeque::new(),
            window_ticks: window.max(1),
            time_base_den,
            sample_rate: sample_rate.max(1),
            channels: channels.max(1) as usize,
            open: None,
        }
    }

    fn frames_per_point(&self) -> usize {
        ((self.sample_rate as i64 * POINT_MS / 1_000).max(1)) as usize
    }

    pub fn push(&mut self, samples: &[f32], timestamp_100ns: i64) {
        if samples.is_empty() {
            return;
        }

        let wanted = self.frames_per_point();
        let total_frames = samples.len() / self.channels;
        let mut offset = 0usize;

        while offset < total_frames {
            let open = match self.open {
                Some(open) => open,
                None => Open {
                    pts: self.ticks(timestamp_100ns, offset),
                    frames: 0,
                    peak: 0.0,
                },
            };

            let take = wanted
                .saturating_sub(open.frames)
                .max(1)
                .min(total_frames - offset);

            let from = offset * self.channels;
            let to = from + take * self.channels;
            let loudest = samples[from..to]
                .iter()
                .fold(0.0f32, |acc, s| acc.max(s.abs()));

            let filled = Open {
                pts: open.pts,
                frames: open.frames + take,
                peak: open.peak.max(loudest),
            };

            if filled.frames >= wanted {
                self.close(filled);
            } else {
                self.open = Some(filled);
            }

            offset += take;
        }
    }

    pub fn flush(&mut self) {
        if let Some(open) = self.open.take() {
            if open.frames > 0 {
                self.close(open);
            }
        }
    }

    fn close(&mut self, open: Open) {
        self.open = None;
        self.points.push_back(Peak {
            pts: open.pts,
            value: quantise(open.peak),
        });
        self.trim();
    }

    fn ticks(&self, timestamp_100ns: i64, frame_offset: usize) -> i64 {
        let within = frame_offset as i64 * SECOND_100NS / self.sample_rate as i64;
        ((timestamp_100ns + within) as i128 * self.time_base_den as i128 / SECOND_100NS as i128)
            as i64
    }

    fn trim(&mut self) {
        let Some(newest) = self.points.back().map(|p| p.pts) else {
            return;
        };
        let keep_from = newest - self.window_ticks - self.time_base_den * 3;
        while self.points.front().is_some_and(|p| p.pts < keep_from) {
            self.points.pop_front();
        }
    }

    pub fn extract(&self, from_pts: i64, to_pts: i64) -> Vec<Peak> {
        if to_pts < from_pts {
            return Vec::new();
        }
        self.points
            .iter()
            .skip_while(|p| p.pts < from_pts)
            .take_while(|p| p.pts <= to_pts)
            .copied()
            .collect()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
}

pub fn quantise(peak: f32) -> u8 {
    (peak.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn peaks_of(samples: &[f32], sample_rate: u32, channels: usize) -> Vec<u8> {
    let step = (sample_rate as i64 * POINT_MS / 1_000).max(1) as usize * channels.max(1);
    samples
        .chunks(step)
        .map(|window| quantise(window.iter().fold(0.0f32, |acc, s| acc.max(s.abs()))))
        .collect()
}
