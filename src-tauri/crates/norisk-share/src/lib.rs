mod decode;
mod frame;
mod layer;
mod receive;
mod rtc;
#[cfg(windows)]
mod send;
#[cfg(not(windows))]
#[path = "send_unsupported.rs"]
mod send;
mod source;
mod stats;
mod watch;

pub use decode::{Decoder, SystemDecoder};
pub use frame::{Frame, LatestFrame, MAX_HEIGHT, MAX_WIDTH};
pub use layer::Layer;
pub use send::{availability, game_window, list_sources, thumbnail, Share};
pub use source::{Availability, Quality, ShareSource, SourceId, Thumbnail};
pub use watch::Watch;
