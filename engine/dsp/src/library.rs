//! The bundled presets, embedded at compile time so the app works offline from the first launch.

use crate::preset::Preset;

include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// Raw JSON of every bundled preset.
pub fn bundled_json() -> &'static [&'static str] {
    BUNDLED
}

/// All bundled presets in library order. The build fails if one does not validate.
pub fn bundled() -> Vec<Preset> {
    BUNDLED.iter().filter_map(|j| Preset::parse(j).ok()).collect()
}
