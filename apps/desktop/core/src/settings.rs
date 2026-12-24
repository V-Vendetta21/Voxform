//! User settings: one versioned document.

use crate::hotkeys::Hotkeys;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use voxform_audio::EngineConfig;

pub const SCHEMA: u32 = 2;
pub const DEFAULT_VOICE: &str = "core.transparent";
pub const TIMELINE: &str = "timeline.decades";
pub const MAX_PINS: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema: u32,
    pub onboarded: bool,
    pub audio: EngineConfig,
    /// While the voice changer is on, its virtual microphone is the system's default one.
    pub everywhere: bool,
    pub active: Active,
    /// Pinned presets in overlay order. The first ones have hotkeys.
    pub pins: Vec<String>,
    pub recent: Vec<String>,
    pub overlay: Overlay,
    pub hotkeys: Hotkeys,
    pub look: Look,
    pub startup: Startup,
    pub updates: Updates,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Active {
    /// A preset id. The Timeline is a voice too; `age` applies when it is selected.
    pub voice: String,
    pub intensity: f32,
    pub age: f32,
    pub space: Option<String>,
    pub space_intensity: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlaySize {
    Small,
    #[default]
    Medium,
    Large,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    /// When off, the overlay window does not exist at all.
    pub enabled: bool,
    pub visible: bool,
    pub expanded: bool,
    pub click_through: bool,
    pub opacity: f32,
    pub size: OverlaySize,
    /// Physical pixels. `None` places it at the top centre of the main screen.
    pub position: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Motion {
    #[default]
    System,
    Reduced,
    Full,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub motion: Motion,
    pub high_contrast: bool,
    /// Slower meters and no moving traces.
    pub quiet: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Startup {
    pub with_system: bool,
    pub hidden: bool,
    pub close_to_tray: bool,
    /// Open the audio devices when the app starts.
    pub resume_audio: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Stable,
    Preview,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Updates {
    /// Off until the user turns it on: Voxform makes no network request on its own.
    pub automatic: bool,
    pub channel: Channel,
    /// Unix seconds.
    pub last_check: Option<u64>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            onboarded: false,
            audio: EngineConfig::default(),
            everywhere: false,
            active: Active::default(),
            pins: ["core.deep", "core.storyteller", "core.android", "core.hologram", "core.abyss"].map(String::from).to_vec(),
            recent: vec![],
            overlay: Overlay::default(),
            hotkeys: Hotkeys::default(),
            look: Look::default(),
            startup: Startup::default(),
            updates: Updates::default(),
        }
    }
}

impl Default for Active {
    fn default() -> Self {
        Self { voice: DEFAULT_VOICE.into(), intensity: 1.0, age: 30.0, space: None, space_intensity: 1.0 }
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            enabled: false,
            visible: true,
            expanded: false,
            click_through: false,
            opacity: 0.95,
            size: OverlaySize::Medium,
            position: None,
        }
    }
}

impl Default for Startup {
    fn default() -> Self {
        Self { with_system: false, hidden: false, close_to_tray: true, resume_audio: true }
    }
}

/// Version 1 stored the overlay scale as a number and favourites under another name.
pub fn migrate(v: &mut Value) {
    let Some(o) = v.as_object_mut() else { return };
    if o.get("schema").and_then(Value::as_u64).unwrap_or(1) < 2 {
        if let Some(f) = o.remove("favourites") {
            o.entry("pins").or_insert(f);
        }
        if let Some(ov) = o.get_mut("overlay").and_then(Value::as_object_mut) {
            if let Some(s) = ov.remove("scale").and_then(|s| s.as_f64()) {
                let size = if s < 0.9 {
                    "small"
                } else if s > 1.15 {
                    "large"
                } else {
                    "medium"
                };
                ov.insert("size".into(), size.into());
            }
        }
        o.insert("schema".into(), 2.into());
    }
}

impl Settings {
    /// Brings values from disk, IPC or an import into range. Unknown preset ids are handled by the
    /// library, not here, because a pack may be installed later.
    pub fn sanitized(mut self) -> Self {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.schema = SCHEMA;
        self.audio = self.audio.sanitized();
        self.active.intensity = fix(self.active.intensity, 0.0, 1.0, 1.0);
        self.active.space_intensity = fix(self.active.space_intensity, 0.0, 1.0, 1.0);
        self.active.age = fix(self.active.age, 10.0, 100.0, 30.0);
        self.overlay.opacity = fix(self.overlay.opacity, 0.35, 1.0, 0.95);
        let mut seen = std::collections::HashSet::new();
        self.pins.retain(|p| seen.insert(p.clone()));
        self.pins.truncate(MAX_PINS);
        self.recent.truncate(8);
        self.hotkeys = self.hotkeys.sanitized();
        self
    }
}
