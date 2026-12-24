//! Voxform's DSP core.
//!
//! No I/O, no threads, no platform code: samples in, samples out. The same crate runs inside the
//! desktop app, the command-line tools, the tests and (compiled to WebAssembly) the website demo.

#![forbid(unsafe_code)]

pub mod chain;
pub mod graph;
pub mod library;
pub mod limiter;
pub mod preset;
pub mod stages;
pub mod trace;
pub mod util;

pub use chain::Chain;
pub use graph::{Cleanup, Command, Garbage, LiveGraph, Meters, Play, SoundRoute};
pub use preset::{Kind, Preset};
pub use stages::Quality;
