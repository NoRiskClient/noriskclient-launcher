use std::collections::VecDeque;

use super::Packet;

pub struct AudioRing {
    packets: VecDeque<Packet>,
    window_ticks: i64,
    time_base_den: i64,
    bytes: u64,
}

impl AudioRing {
    pub fn new(window_seconds: f32, time_base_den: i64) -> Self {
        let window = (window_seconds.max(0.0) as f64 * time_base_den as f64) as i64;
        Self {
            packets: VecDeque::new(),
            window_ticks: window.max(1),
            time_base_den,
            bytes: 0,
        }
    }

    pub fn push(&mut self, packet: Packet) {
        self.bytes += packet.len() as u64;
        self.packets.push_back(packet);
        self.trim();
    }

    fn trim(&mut self) {
        let Some(newest) = self.packets.back().map(|p| p.pts) else {
            return;
        };
        let keep_from = newest - self.window_ticks - self.slack_ticks();

        while let Some(front) = self.packets.front() {
            if front.pts < keep_from {
                self.bytes -= front.len() as u64;
                self.packets.pop_front();
            } else {
                break;
            }
        }
    }

    fn slack_ticks(&self) -> i64 {
        self.time_base_den * 3
    }

    pub fn extract(&self, from_pts: i64, to_pts: i64) -> Vec<Packet> {
        if to_pts < from_pts || self.packets.is_empty() {
            return Vec::new();
        }

        let first = self
            .packets
            .iter()
            .rposition(|p| p.pts <= from_pts)
            .unwrap_or(0);

        self.packets
            .iter()
            .skip(first)
            .take_while(|p| p.pts <= to_pts)
            .cloned()
            .collect()
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.packets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.packets.is_empty()
    }

    pub fn duration_seconds(&self) -> f64 {
        match (self.packets.front(), self.packets.back()) {
            (Some(first), Some(last)) => {
                (last.pts - first.pts) as f64 / self.time_base_den as f64
            }
            _ => 0.0,
        }
    }
}
