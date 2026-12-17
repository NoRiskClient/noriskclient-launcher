use std::sync::Mutex;

#[derive(Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub sequence: u32,
    pub rgba: Vec<u8>,
}

#[derive(Default)]
pub struct LatestFrame(Mutex<Frame>);

impl LatestFrame {
    pub fn publish(&self, width: u32, height: u32, fill: impl FnOnce(&mut [u8])) {
        let Ok(mut frame) = self.0.lock() else { return };
        frame.rgba.resize(width as usize * height as usize * 4, 0);
        fill(&mut frame.rgba);
        frame.width = width;
        frame.height = height;
        frame.sequence = frame.sequence.wrapping_add(1).max(1);
    }

    pub fn read<R>(&self, read: impl FnOnce(&Frame) -> R) -> Option<R> {
        self.0.lock().ok().map(|frame| read(&frame))
    }

    pub fn clear(&self) {
        if let Ok(mut frame) = self.0.lock() {
            *frame = Frame { sequence: frame.sequence, ..Frame::default() };
        }
    }
}
