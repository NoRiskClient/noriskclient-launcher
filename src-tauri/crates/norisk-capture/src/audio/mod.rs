pub mod mix;

mod format;

#[cfg(any(windows, target_os = "linux"))]
pub mod decoder;
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub mod denoise;
#[cfg(any(windows, target_os = "linux"))]
pub mod encoder;
#[cfg(any(windows, target_os = "linux"))]
pub mod file;
#[cfg(windows)]
pub mod wasapi;

pub use format::AudioFormat;
pub use mix::{MixedBlock, Mixer, Track};

#[cfg(any(windows, target_os = "linux"))]
pub use decoder::AudioDecoder;
#[cfg(any(windows, target_os = "linux"))]
pub use encoder::AudioEncoder;
#[cfg(windows)]
pub use wasapi::{AudioDevice, AudioSource, LoopbackCapture};

pub const MIX_LABEL: &str = "Mix";

pub const MIC_LABEL: &str = "Microphone";

pub const GAME_LABEL: &str = "Game";

pub const MUSIC_LABEL: &str = "Music";
