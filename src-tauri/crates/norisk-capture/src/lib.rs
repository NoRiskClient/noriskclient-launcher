pub mod buffer;

pub mod audio;
#[cfg(windows)]
pub mod capture;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) mod av;
#[cfg(windows)]
pub(crate) mod codec;
#[cfg(windows)]
pub mod encoder;
#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod ipc;
#[cfg(windows)]
pub mod gif;
#[cfg(windows)]
pub mod overlay;
#[cfg(windows)]
pub mod trim;
#[cfg(windows)]
pub mod preview;
#[cfg(windows)]
pub mod render;
pub mod watchdog;
#[cfg(any(windows, target_os = "linux"))]
pub mod writer;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "linux")]
pub mod linux;
