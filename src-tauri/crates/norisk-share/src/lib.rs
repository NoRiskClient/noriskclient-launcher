mod decode;
mod frame;
mod rtc;
#[cfg(windows)]
mod send;
#[cfg(not(windows))]
#[path = "send_unsupported.rs"]
mod send;
mod source;
mod watch;

pub use decode::{Decoder, SystemDecoder};
pub use frame::{Frame, LatestFrame, MAX_HEIGHT, MAX_WIDTH};
pub use send::{list_sources, thumbnail, Share};
pub use source::{Quality, ShareSource, SourceId, Thumbnail};
pub use watch::Watch;
