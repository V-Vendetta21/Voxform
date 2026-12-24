//! Live audio for Voxform.
//!
//! [`Engine`] owns a controller thread. The controller opens device streams, reacts to unplugged
//! or changed devices, and rebuilds what is needed. Audio callbacks run [`core::Core`] and never
//! allocate, lock or wait.
//!
//! Microphone samples exist only in the ring buffers and filter states of a running stream. There
//! is no code path in this crate that writes captured audio to a file or a socket.

mod core;
mod engine;
mod io;
#[cfg(target_os = "linux")]
mod pulse;
pub mod resample;
pub mod sounds;

pub use engine::*;
pub use io::{DeviceInfo, DeviceList};
pub use voxform_dsp as dsp;
pub use voxform_platform as platform;

/// The engine always processes at this rate; devices with other rates are converted.
pub const ENGINE_RATE: f32 = 48_000.0;
