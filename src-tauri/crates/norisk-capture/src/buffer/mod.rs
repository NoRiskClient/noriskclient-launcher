pub mod audio;
pub mod peaks;

pub use audio::AudioRing;
pub use peaks::{Peak, PeakRing};

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub data: Arc<[u8]>,
    pub pts: i64,
    pub dts: i64,
    pub keyframe: bool,
}

impl Packet {
    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Segment {
    pub packets: Vec<Packet>,
    pub start_pts: i64,
    pub end_pts: i64,
    pub bytes: u64,
}

impl Segment {
    fn new(first: Packet) -> Self {
        let bytes = first.len() as u64;
        Self {
            start_pts: first.pts,
            end_pts: first.pts,
            packets: vec![first],
            bytes,
        }
    }

    fn push(&mut self, packet: Packet) {
        self.end_pts = self.end_pts.max(packet.pts);
        self.bytes += packet.len() as u64;
        self.packets.push(packet);
    }

    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub packets: Vec<Packet>,
    pub start_pts: i64,
    pub end_pts: i64,
    pub bytes: u64,
    pub playback_start_pts: i64,
}

impl Clip {
    pub fn duration_seconds(&self, time_base_den: i64) -> f64 {
        if time_base_den == 0 {
            return 0.0;
        }
        (self.end_pts - self.playback_start_pts) as f64 / time_base_den as f64
    }

    pub fn stored_seconds(&self, time_base_den: i64) -> f64 {
        if time_base_den == 0 {
            return 0.0;
        }
        (self.end_pts - self.start_pts) as f64 / time_base_den as f64
    }
}

pub struct RingBuffer {
    closed: VecDeque<Segment>,
    open: Option<Segment>,
    window_ticks: i64,
    time_base_den: i64,
    dropped_before_first_keyframe: u64,
    newest_at: Option<Instant>,
}

impl RingBuffer {
    pub fn new(window_seconds: f32, time_base_den: i64) -> Self {
        let window = (window_seconds.max(0.0) as f64 * time_base_den as f64) as i64;
        Self {
            closed: VecDeque::new(),
            open: None,
            window_ticks: window.max(1),
            time_base_den,
            dropped_before_first_keyframe: 0,
            newest_at: None,
        }
    }

    pub fn push(&mut self, packet: Packet) {
        if packet.keyframe {
            if let Some(finished) = self.open.take() {
                self.closed.push_back(finished);
            }
            self.open = Some(Segment::new(packet));
            self.newest_at = Some(Instant::now());
            self.trim();
            return;
        }

        match self.open.as_mut() {
            Some(segment) => segment.push(packet),
            None => {
                self.dropped_before_first_keyframe += 1;
                return;
            }
        }

        self.newest_at = Some(Instant::now());
        self.trim();
    }

    pub fn shrink_window(&mut self, seconds: f32) {
        let ticks = (seconds.max(0.0) as f64 * self.time_base_den as f64) as i64;
        self.window_ticks = ticks.max(1);
        self.trim();
    }

    fn trim(&mut self) {
        while self.closed.len() > 1 {
            let newest_end = self.newest_pts();
            let after_removal = match self.closed.get(1) {
                Some(next) => newest_end - next.start_pts,
                None => break,
            };
            if after_removal >= self.window_ticks {
                self.closed.pop_front();
            } else {
                break;
            }
        }
    }

    pub fn newest_pts(&self) -> i64 {
        self.open
            .as_ref()
            .map(|s| s.end_pts)
            .or_else(|| self.closed.back().map(|s| s.end_pts))
            .unwrap_or(0)
    }

    pub fn recorded_until_ms(&self, clip: &Clip) -> Option<i64> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_millis() as i64;
        let idle = self.newest_at?.elapsed().as_millis() as i64;
        let left_out = (self.newest_pts() - clip.end_pts).max(0) as i128 * 1_000 / self.time_base_den.max(1) as i128;
        Some(now - idle - left_out as i64)
    }

    pub fn oldest_pts(&self) -> i64 {
        self.closed
            .front()
            .or(self.open.as_ref())
            .map(|s| s.start_pts)
            .unwrap_or(0)
    }

    pub fn duration_seconds(&self) -> f64 {
        if self.is_empty() {
            return 0.0;
        }
        (self.newest_pts() - self.oldest_pts()) as f64 / self.time_base_den as f64
    }

    pub fn bytes(&self) -> u64 {
        self.closed.iter().map(|s| s.bytes).sum::<u64>()
            + self.open.as_ref().map_or(0, |s| s.bytes)
    }

    pub fn segment_count(&self) -> usize {
        self.closed.len() + usize::from(self.open.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.closed.is_empty() && self.open.is_none()
    }

    pub fn dropped_before_first_keyframe(&self) -> u64 {
        self.dropped_before_first_keyframe
    }

    pub fn extract(&self, from_pts: i64, to_pts: i64) -> Option<Clip> {
        if to_pts < from_pts || self.is_empty() {
            return None;
        }

        let segments = self
            .closed
            .iter()
            .chain(self.open.iter())
            .collect::<Vec<_>>();

        let first = segments
            .iter()
            .rposition(|s| s.start_pts <= from_pts)
            .unwrap_or(0);

        let mut packets = Vec::new();
        let mut bytes = 0u64;

        for segment in &segments[first..] {
            if segment.start_pts > to_pts {
                break;
            }
            for packet in &segment.packets {
                if packet.pts > to_pts {
                    break;
                }
                bytes += packet.len() as u64;
                packets.push(packet.clone());
            }
        }

        if packets.is_empty() {
            return None;
        }

        let start_pts = packets[0].pts;

        Some(Clip {
            start_pts,
            end_pts: packets.last().map_or(0, |p| p.pts),
            bytes,
            playback_start_pts: from_pts.max(start_pts),
            packets,
        })
    }

    pub fn extract_around(&self, event_pts: i64, pre: f32, post: f32) -> Option<Clip> {
        let pre_ticks = (pre.max(0.0) as f64 * self.time_base_den as f64) as i64;
        let post_ticks = (post.max(0.0) as f64 * self.time_base_den as f64) as i64;
        self.extract(event_pts - pre_ticks, event_pts + post_ticks)
    }
}
