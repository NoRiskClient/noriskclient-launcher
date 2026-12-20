#[cfg(any(target_os = "macos", feature = "test-api"))]
pub(crate) mod annexb;
#[cfg(windows)]
pub(crate) mod mf;
#[cfg(target_os = "linux")]
pub(crate) mod cisco;
#[cfg(target_os = "macos")]
pub(crate) mod videotoolbox;

#[cfg(windows)]
pub use mf::MfDecoder as SystemDecoder;
#[cfg(target_os = "linux")]
pub use cisco::CiscoOpenH264 as SystemDecoder;
#[cfg(target_os = "macos")]
pub use videotoolbox::VideoToolbox as SystemDecoder;
use crate::frame::LatestFrame;

pub trait Decoder: Send {
    fn decode(&mut self, annex_b: &[u8], into: &LatestFrame) -> Result<bool, String>;

    fn failure(&self) -> Option<String> {
        None
    }
}
