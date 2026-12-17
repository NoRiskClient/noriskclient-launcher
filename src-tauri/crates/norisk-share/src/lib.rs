mod decode;
mod frame;
mod watch;

pub use decode::{Decoder, SystemDecoder};
#[cfg(target_os = "macos")]
pub use decode::VideoToolbox;
pub use frame::{Frame, LatestFrame, MAX_HEIGHT, MAX_WIDTH};
pub use watch::Watch;
