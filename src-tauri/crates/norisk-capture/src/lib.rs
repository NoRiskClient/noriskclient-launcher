pub mod buffer;

pub mod audio;
#[cfg(windows)]
pub mod capture;
#[cfg(any(windows, target_os = "linux"))]
pub mod av;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod codec;
#[cfg(windows)]
pub mod encoder;
#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod ipc;
#[cfg(any(windows, target_os = "linux"))]
pub mod gif;
#[cfg(any(windows, target_os = "linux"))]
pub mod overlay;
#[cfg(any(windows, target_os = "linux"))]
pub mod scale;
#[cfg(any(windows, target_os = "linux"))]
pub mod backdrop;
#[cfg(any(windows, target_os = "linux"))]
pub mod music;
#[cfg(any(windows, target_os = "linux"))]
pub mod sticker;
#[cfg(any(windows, target_os = "linux"))]
pub mod fade;
#[cfg(any(windows, target_os = "linux"))]
pub mod sound;
#[cfg(any(windows, target_os = "linux"))]
pub mod zoom;
#[cfg(any(windows, target_os = "linux"))]
pub mod pace;
#[cfg(any(windows, target_os = "linux"))]
pub mod look;
#[cfg(any(windows, target_os = "linux"))]
pub mod join;
#[cfg(any(windows, target_os = "linux"))]
pub mod stretch;
#[cfg(any(windows, target_os = "linux"))]
pub mod trim;
#[cfg(any(windows, target_os = "linux"))]
pub mod preview;
#[cfg(any(windows, target_os = "linux"))]
pub mod render;
pub mod picture;
pub mod text_style;
pub mod watchdog;
pub mod wrap;
#[cfg(any(windows, target_os = "linux"))]
pub mod writer;
#[cfg(any(windows, target_os = "linux"))]
pub mod edits;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;
