//! Everything the desktop app knows and decides, without a window system, so that it can be tested
//! as plain Rust. The Tauri shell in `../src-tauri` only forwards commands and events.

pub mod app;
pub mod cable;
pub mod everywhere;
pub mod hotkeys;
pub mod library;
pub mod packs;
pub mod settings;
pub mod soundboard;
pub mod store;

pub use app::App;

/// Errors are sentences for the person using the app.
pub type Res<T = ()> = Result<T, String>;
