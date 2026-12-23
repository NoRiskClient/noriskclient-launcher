pub mod api;
pub mod auth;
#[cfg(desktop)]
pub mod downloads;
pub mod dto;
#[cfg(desktop)]
pub mod installer;
#[cfg(desktop)]
pub mod launch;
#[cfg(not(desktop))]
pub mod launch {
    pub mod sandbox;
    pub mod version;
}
#[cfg(desktop)]
pub mod modloader;
#[cfg(desktop)]
pub mod temp_profile;

pub use api::*;
pub use auth::*;
#[cfg(desktop)]
pub use launch::*;
