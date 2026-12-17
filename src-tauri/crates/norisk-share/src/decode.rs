#[cfg(any(target_os = "macos", test))]
mod annexb;
#[cfg(windows)]
mod mf;
#[cfg(not(windows))]
mod openh264;
#[cfg(target_os = "macos")]
mod videotoolbox;
#[cfg(target_os = "macos")]
pub use videotoolbox::VideoToolbox;

#[cfg(windows)]
pub use mf::MfDecoder as SystemDecoder;
#[cfg(not(windows))]
pub use openh264::OpenH264 as SystemDecoder;

use crate::frame::LatestFrame;

pub trait Decoder: Send {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String>;
}
