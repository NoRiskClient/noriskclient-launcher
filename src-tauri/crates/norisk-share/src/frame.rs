use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const MAX_WIDTH: u32 = 3840;
pub const MAX_HEIGHT: u32 = 2160;

#[derive(Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub sequence: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn fill(&mut self, width: u32, height: u32, fill: impl FnOnce(&mut [u8])) -> bool {
        if width > MAX_WIDTH || height > MAX_HEIGHT {
            return false;
        }
        self.rgba.resize(width as usize * height as usize * 4, 0);
        fill(&mut self.rgba);
        self.width = width;
        self.height = height;
        true
    }
}

#[derive(Default)]
pub struct LatestFrame {
    shared: Mutex<Frame>,
    front: Mutex<Frame>,
    size: AtomicU64,
}

impl LatestFrame {
    pub fn publish(&self, back: &mut Frame) {
        let Ok(mut shared) = self.shared.lock() else { return };
        self.size.store((back.width as u64) << 32 | back.height as u64, Ordering::Relaxed);
        let sequence = shared.sequence.wrapping_add(1).max(1);
        std::mem::swap(&mut *shared, back);
        shared.sequence = sequence;
    }

    pub fn size(&self) -> (u32, u32) {
        let size = self.size.load(Ordering::Relaxed);
        ((size >> 32) as u32, size as u32)
    }

    pub fn read<R>(&self, last_sequence: u32, read: impl FnOnce(&Frame) -> R) -> Option<R> {
        let mut front = self.front.lock().ok()?;
        {
            let mut shared = self.shared.lock().ok()?;
            if shared.sequence != front.sequence && !shared.rgba.is_empty() {
                std::mem::swap(&mut *shared, &mut *front);
                shared.sequence = front.sequence;
            }
        }
        (front.sequence != last_sequence && !front.rgba.is_empty()).then(|| read(&front))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, value: u8) -> Frame {
        let mut frame = Frame::default();
        assert!(frame.fill(width, height, |rgba| rgba.fill(value)));
        frame
    }

    #[test]
    fn the_reader_sees_the_newest_frame_once() {
        let latest = LatestFrame::default();
        assert_eq!(latest.read(0, |f| f.sequence), None);
        let mut back = frame(2, 1, 1);
        latest.publish(&mut back);
        let mut back = frame(2, 1, 2);
        latest.publish(&mut back);
        assert_eq!(latest.read(0, |f| (f.sequence, f.rgba[0], f.width)), Some((2, 2, 2)));
        assert_eq!(latest.read(2, |f| f.sequence), None, "nothing new");
        let mut back = frame(1, 1, 3);
        latest.publish(&mut back);
        assert_eq!(latest.read(2, |f| (f.sequence, f.rgba.len())), Some((3, 4)));
    }

    #[test]
    fn frames_larger_than_4k_are_refused() {
        let mut frame = Frame::default();
        assert!(frame.fill(MAX_WIDTH, MAX_HEIGHT, |_| {}));
        assert!(!frame.fill(MAX_WIDTH + 1, 1, |_| {}));
        assert!(!frame.fill(1, MAX_HEIGHT + 1, |_| {}));
        assert!(!frame.fill(40_000, 40_000, |_| panic!("not filled")));
    }
}
