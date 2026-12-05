use std::collections::BTreeMap;

const RESTART_GAP: i64 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Audio(Vec<u8>),
    Lost,
}

pub struct JitterBuffer {
    frames: BTreeMap<i64, Vec<u8>>,
    next: Option<i64>,
    playing: bool,
    depth: usize,
    capacity: usize,
}

impl JitterBuffer {
    pub fn new(depth: usize, capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self { frames: BTreeMap::new(), next: None, playing: false, depth: depth.clamp(1, capacity), capacity }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn push(&mut self, seq: i64, data: Vec<u8>) -> bool {
        if let Some(next) = self.next {
            if seq >= next + RESTART_GAP || seq <= next - RESTART_GAP {
                self.frames.clear();
                self.next = None;
                self.playing = false;
            } else if seq < next {
                return false;
            }
        }
        if self.frames.contains_key(&seq) {
            return false;
        }
        self.frames.insert(seq, data);
        while self.frames.len() > self.capacity {
            self.frames.pop_first();
        }
        true
    }

    pub fn pop(&mut self) -> Option<Frame> {
        if !self.playing {
            if self.frames.len() < self.depth {
                return None;
            }
            self.playing = true;
        }
        let Some(&first) = self.frames.keys().next() else {
            self.playing = false;
            return None;
        };
        let next = match self.next {
            Some(next) if first - next <= self.capacity as i64 => next,
            _ => first,
        };
        self.next = Some(next + 1);
        Some(match self.frames.remove(&next) {
            Some(data) => Frame::Audio(data),
            None => Frame::Lost,
        })
    }
}
