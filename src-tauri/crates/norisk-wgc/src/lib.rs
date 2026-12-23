#![cfg(windows)]

pub mod convert;
pub mod device;
pub mod flip;
pub mod screen;
pub mod shared;
pub mod wgc;
pub mod window;

pub use convert::{fit_output, Converter};
pub use device::CaptureDevice;
pub use shared::{describe, open_shared_texture};
pub use wgc::{BgraFrame, CaptureSession, CaptureStats, FrameSink, Source};
pub use window::{GameWindow, WindowState};

pub fn utf16_to_string(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}
