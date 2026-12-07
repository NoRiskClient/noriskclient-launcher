#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl AudioFormat {
    pub fn frame_count(&self, samples: usize) -> usize {
        samples / self.channels.max(1) as usize
    }
}
