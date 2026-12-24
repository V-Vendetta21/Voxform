//! The one place where state changes. Every window, the tray and the hotkeys go through [`App`].

use crate::{
    cable,
    everywhere::{self, Everywhere},
    hotkeys,
    library::{Card, Library, Origin},
    packs::{self, Fetch, Index},
    settings::{self, Active, Settings, DEFAULT_VOICE},
    soundboard::{Collection, Sound, Soundboard},
    store::{self, Loaded},
    Res,
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use voxform_audio::{DeviceList, DeviceRef, Engine, Meters, Status, UnitState, Verification};
pub use voxform_dsp::trace::Timeline;
use voxform_dsp::{
    preset::Issue,
    stages::{StageSpec, STAGES},
    trace, Kind, Preset,
};
use voxform_platform::{self as platform, defaults, managed, PlatformInfo};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Everything a window needs to draw itself, apart from the preset and sound lists, which are
/// large and carry their own revision.
#[derive(Clone, Debug, Serialize)]
pub struct Snapshot {
    pub settings: Settings,
    pub status: Status,
    /// Whether applications that use the default microphone hear Voxform.
    pub everywhere: everywhere::State,
    pub library: u64,
    pub sounds: u64,
    /// The Voice Lab is playing an unsaved draft instead of the selected voice.
    pub drafting: bool,
    pub shortcut_errors: BTreeMap<String, String>,
    /// Something the user should know once, for example about a damaged settings file.
    pub notice: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct About {
    pub version: &'static str,
    pub platform: PlatformInfo,
    pub data_dir: String,
    pub pack_source: &'static str,
    pub stages: &'static [StageSpec],
    pub actions: Vec<(&'static str, &'static str, &'static str)>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct News {
    pub index: Index,
    /// Pack ids that are installed in the listed version.
    pub installed: Vec<String>,
    pub app_update: Option<packs::AppRelease>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Board {
    pub sounds: Vec<Sound>,
    pub collections: Vec<Collection>,
}

struct Inner {
    settings: Settings,
    library: Library,
    sounds: Soundboard,
    draft: Option<Preset>,
    shortcut_errors: BTreeMap<String, String>,
    notice: Option<String>,
    index: Option<Index>,
    unsaved: bool,
    last: Option<(Status, everywhere::State, bool)>,
}

pub struct App {
    inner: Mutex<Inner>,
    engine: Engine,
    dir: PathBuf,
    net: Box<dyn Fetch>,
    /// Never lock this while holding `inner`.
    everywhere: Mutex<Everywhere>,
    /// Default devices from before a cable was set up, until they have been put back.
    before_cable: Mutex<Option<(cable::Before, Instant)>>,
    installing: Mutex<()>,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// RFC 7396: `null` removes a member, which resets it to its default.
fn merge(target: &mut Value, patch: Value) {
    match patch {
        Value::Object(p) => {
            if !target.is_object() {
                *target = json!({});
            }
            let t = target.as_object_mut().unwrap();
            for (k, v) in p {
                if v.is_null() {
                    t.remove(&k);
                } else {
                    merge(t.entry(k).or_insert(Value::Null), v);
                }
            }
        }
        v => *target = v,
    }
}

impl App {
    pub fn new(dir: PathBuf, net: Box<dyn Fetch>) -> Self {
        let mut notice = None;
        let mut settings = match store::load::<Settings>(&dir.join("settings.json"), settings::migrate) {
            Loaded::Ok(s) => s.sanitized(),
            Loaded::Missing => Settings::default(),
            Loaded::Damaged(p) => {
                notice = Some(format!(
                    "Your settings file was damaged, so Voxform started with defaults. The old file is kept as {}.",
                    p.display()
                ));
                Settings::default()
            }
        };
        if !settings.startup.resume_audio {
            settings.audio.running = false;
        }
        let library = Library::load(dir.join("presets"), &packs::installed(&dir.join("packs")));
        let sounds = Soundboard::load(dir.join("sounds"));
        let app = Self {
            inner: Mutex::new(Inner {
                settings,
                library,
                sounds,
                draft: None,
                shortcut_errors: BTreeMap::new(),
                notice,
                index: None,
                unsaved: false,
                last: None,
            }),
            engine: Engine::new(),
            everywhere: Mutex::new(Everywhere::new(dir.clone(), Box::new(defaults::System))),
            before_cable: Mutex::new(cable::Before::load(&dir).map(|b| (b, Instant::now()))),
            installing: Mutex::new(()),
            dir,
            net,
        };
        {
            let mut i = app.lock();
            i.repair();
            app.engine.configure(i.settings.audio.clone());
            app.voice(&i);
            app.space(&i);
        }
        app
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic in one command must not take the whole app down with a poisoned lock.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn everywhere(&self) -> MutexGuard<'_, Everywhere> {
        self.everywhere.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    fn voice(&self, i: &Inner) {
        let a = &i.settings.active;
        match (&i.draft, i.library.get(&a.voice)) {
            (Some(d), _) => self.engine.set_voice(Some(d), 1.0),
            (None, Some(p)) if p.kind == Kind::Timeline => self.engine.set_voice(Some(&p.at_age(a.age)), a.intensity),
            (None, p) => self.engine.set_voice(p, a.intensity),
        }
    }

    fn space(&self, i: &Inner) {
        let a = &i.settings.active;
        self.engine.set_space(a.space.as_ref().and_then(|s| i.library.get(s)), a.space_intensity);
    }

    pub fn snapshot(&self) -> Snapshot {
        let everywhere = self.everywhere().state.clone();
        let i = self.lock();
        Snapshot {
            everywhere,
            settings: i.settings.clone(),
            status: self.engine.status(),
            library: i.library.revision,
            sounds: i.sounds.revision,
            drafting: i.draft.is_some(),
            shortcut_errors: i.shortcut_errors.clone(),
            notice: i.notice.clone(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    pub fn dismiss_notice(&self) {
        self.lock().notice = None;
    }

    pub fn about(&self) -> About {
        About {
            version: VERSION,
            platform: platform::info(),
            data_dir: self.dir.display().to_string(),
            pack_source: packs::SOURCE,
            stages: STAGES,
            actions: hotkeys::ACTIONS.to_vec(),
        }
    }

    pub fn meters(&self) -> Meters {
        self.engine.meters()
    }

    /// Call this a few times a second. True when the audio status changed since the last call. Also
    /// writes pending settings and looks after the system's default microphone.
    pub fn tick(&self) -> bool {
        self.put_back_after_cable();
        self.follow();
        self.flush();
        let s = self.engine.status();
        let e = self.everywhere().state.clone();
        let mut i = self.lock();
        let next = Some((s, e, i.draft.is_some()));
        let changed = i.last != next;
        i.last = next;
        changed
    }

    pub fn flush(&self) {
        let mut i = self.lock();
        if std::mem::take(&mut i.unsaved) {
            if let Err(e) = store::save(&self.dir.join("settings.json"), &i.settings) {
                i.notice = Some(e);
            }
        }
    }

    fn apply(&self, i: &mut Inner, new: Settings) {
        let old = std::mem::replace(&mut i.settings, new.sanitized());
        i.repair();
        if old == i.settings {
            return;
        }
        i.unsaved = true;
        let (a, b) = (&old.active, &i.settings.active);
        if a.voice != b.voice {
            let v = b.voice.clone();
            i.draft = None;
            // The normal voice always has its own button.
            if v != DEFAULT_VOICE {
                i.settings.recent.retain(|r| *r != v);
                i.settings.recent.insert(0, v);
                i.settings.recent.truncate(8);
            }
        }
        let b = &i.settings.active;
        if (a.space.as_ref(), a.space_intensity) != (b.space.as_ref(), b.space_intensity) {
            self.space(i);
        }
        if (&a.voice, a.age, a.intensity) != (&b.voice, b.age, b.intensity) {
            self.voice(i);
        }
        if old.audio != i.settings.audio {
            self.engine.configure(i.settings.audio.clone());
        }
    }

    /// Merges a partial settings document. This is how the interface changes almost everything.
    pub fn patch(&self, patch: Value) -> Res {
        let mut i = self.lock();
        let mut doc = serde_json::to_value(&i.settings).map_err(|e| e.to_string())?;
        merge(&mut doc, patch);
        let new: Settings = serde_json::from_value(doc).map_err(|e| format!("This setting is not valid: {e}"))?;
        self.apply(&mut i, new);
        Ok(())
    }

    fn change(&self, f: impl FnOnce(&mut Settings)) {
        let mut i = self.lock();
        let mut s = i.settings.clone();
        f(&mut s);
        self.apply(&mut i, s);
    }

    /// Runs a hotkey, tray or overlay action.
    pub fn action(&self, name: &str) -> Res {
        if let Some(id) = name.strip_prefix("sound:").and_then(|n| n.parse().ok()) {
            return self.play_sound(id);
        }
        if let Some(n) = name.strip_prefix("pin").and_then(|n| n.parse::<usize>().ok()) {
            let id = self.lock().settings.pins.get(n.wrapping_sub(1)).cloned();
            return id.map_or(Ok(()), |id| self.select(&id));
        }
        match name {
            "bypass" => self.change(|s| s.audio.bypass ^= true),
            "mute" => self.change(|s| s.audio.muted ^= true),
            "monitor" => self.change(|s| s.audio.monitor ^= true),
            "overlay" => self.change(|s| {
                // Someone who presses the shortcut wants an overlay, even if it was never enabled.
                s.overlay.visible = !s.overlay.enabled || !s.overlay.visible;
                s.overlay.enabled = true;
            }),
            "overlay_click" => self.change(|s| s.overlay.click_through ^= true),
            "normal" => self.change(|s| {
                s.active = Active { space: None, ..Active::default() };
            }),
            "stop_sounds" => self.engine.stop_all_sounds(),
            "next" | "previous" => self.step(name == "next"),
            _ => return Err(format!("Unknown action \"{name}\".")),
        }
        Ok(())
    }

    /// Moves through the pinned voices, or through the whole library if fewer than two are pinned.
    fn step(&self, forward: bool) {
        let mut i = self.lock();
        let is_voice = |id: &&str| i.library.get(id).is_some_and(|p| p.kind != Kind::Soundspace);
        let pinned: Vec<&str> = i.settings.pins.iter().map(|s| s.as_str()).filter(is_voice).collect();
        let list: Vec<&str> = if pinned.len() > 1 { pinned } else { i.library.voices().collect() };
        let at = list.iter().position(|v| *v == i.settings.active.voice);
        let next = match (at, forward) {
            (Some(k), true) => (k + 1) % list.len(),
            (Some(k), false) => (k + list.len() - 1) % list.len(),
            (None, true) => 0,
            (None, false) => list.len() - 1,
        };
        let mut s = i.settings.clone();
        s.active.voice = list[next].to_string();
        self.apply(&mut i, s);
    }

    /// Activates any preset. Selecting the active soundspace again turns it off.
    pub fn select(&self, id: &str) -> Res {
        let kind = self.lock().library.get(id).map(|p| p.kind).ok_or("This preset is not installed.")?;
        self.change(|s| {
            if kind == Kind::Soundspace {
                s.active.space = (s.active.space.as_deref() != Some(id)).then(|| id.to_string());
            } else {
                s.active.voice = id.into();
            }
        });
        let mut i = self.lock();
        if i.draft.take().is_some() {
            self.voice(&i);
        }
        Ok(())
    }

    pub fn set_shortcut_errors(&self, e: BTreeMap<String, String>) {
        self.lock().shortcut_errors = e;
    }

    /// Assigns a shortcut. Returns a caution if the combination is allowed but unwise.
    pub fn set_shortcut(&self, action: &str, combo: Option<&str>) -> Res<Option<String>> {
        if !hotkeys::is_action(action) {
            return Err("Unknown action.".into());
        }
        let Some(combo) = combo else {
            self.change(|s| {
                s.hotkeys.map.remove(action);
            });
            return Ok(None);
        };
        let combo = hotkeys::normalize(combo)?;
        let i = self.lock();
        if let Some(o) = hotkeys::owner(&i.settings.hotkeys.map, &combo, action) {
            let label = match o.strip_prefix("sound:").and_then(|n| n.parse().ok()).and_then(|n| i.sounds.get(n)) {
                Some(s) => format!("the sound \"{}\"", s.name),
                None => hotkeys::ACTIONS.iter().find(|a| a.0 == o).map_or(o.to_string(), |a| format!("\"{}\"", a.1)),
            };
            return Err(format!("{combo} is already used for {label}."));
        }
        drop(i);
        self.change(|s| {
            s.hotkeys.map.insert(action.into(), combo.clone());
        });
        Ok(hotkeys::caution(&combo))
    }

    pub fn reset_shortcuts(&self) {
        self.change(|s| {
            // Sound shortcuts are personal; only the built-in actions go back to their defaults.
            let sounds: Vec<_> =
                s.hotkeys.map.iter().filter(|(a, _)| a.starts_with("sound:")).map(|(a, k)| (a.clone(), k.clone())).collect();
            s.hotkeys = hotkeys::Hotkeys::default();
            for (a, k) in sounds {
                if hotkeys::owner(&s.hotkeys.map, &k, &a).is_none() {
                    s.hotkeys.map.insert(a, k);
                }
            }
        });
    }

    // Presets

    pub fn cards(&self) -> Vec<Card> {
        self.lock().library.cards()
    }

    pub fn preset(&self, id: &str) -> Res<Preset> {
        self.lock().library.get(id).cloned().ok_or("This preset is not installed.".into())
    }

    /// Plays an unsaved preset, or returns to the selected voice with `None`.
    pub fn draft(&self, p: Option<Value>) -> Vec<Issue> {
        let parsed = p.map(|v| Preset::parse(&v.to_string())).transpose();
        let mut i = self.lock();
        match parsed {
            // The last valid draft keeps playing while the text is being edited.
            Err(e) => e,
            Ok(d) => {
                if i.draft != d {
                    i.draft = d;
                    self.voice(&i);
                }
                vec![]
            }
        }
    }

    pub fn save_preset(&self, p: Value, select: bool) -> Res<String> {
        let p = Preset::parse(&p.to_string()).map_err(|e| e.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("\n"))?;
        let kind = p.kind;
        let id = self.lock().library.save(p)?;
        if select && kind != Kind::Soundspace {
            self.lock().draft = None;
            self.change(|s| s.active.voice = id.clone());
        }
        self.reapply();
        Ok(id)
    }

    /// Stores the current Timeline position as an ordinary voice.
    pub fn save_age(&self, name: &str) -> Res<String> {
        let mut i = self.lock();
        let a = i.settings.active.clone();
        let t = i.library.get(&a.voice).filter(|p| p.kind == Kind::Timeline).ok_or("Select the Timeline first.")?;
        let mut p = t.at_age(a.age);
        // The intensity becomes part of the saved voice.
        let values = p.resolve(a.intensity);
        for (def, r) in p.chain.iter_mut().filter(|d| d.enabled).zip(values) {
            let spec = voxform_dsp::stages::spec(r.stage).unwrap();
            for (ps, v) in spec.params.iter().zip(r.values) {
                if !matches!(ps.curve, voxform_dsp::stages::Curve::Choice(_)) {
                    def.params.insert(ps.id.into(), voxform_dsp::preset::ParamValue::Number(v));
                }
            }
        }
        p.id = String::new();
        p.name = name.trim().chars().take(32).collect();
        p.category = "natural".into();
        p.description = format!("Timeline at {:.0}.", a.age);
        p.tags = vec!["timeline".into()];
        p.author = "You".into();
        i.library.save(p)
    }

    pub fn delete_preset(&self, id: &str) -> Res {
        let mut i = self.lock();
        i.library.delete(id)?;
        let mut s = i.settings.clone();
        s.pins.retain(|p| p != id);
        s.recent.retain(|p| p != id);
        self.apply(&mut i, s);
        Ok(())
    }

    pub fn import_preset(&self, path: &Path) -> Res<String> {
        let size = std::fs::metadata(path).map_err(|e| format!("Could not open the file: {e}"))?.len();
        if size > voxform_dsp::preset::MAX_BYTES as u64 {
            return Err("The file is too large to be a preset.".into());
        }
        let text = std::fs::read_to_string(path).map_err(|_| "This is not a text file.".to_string())?;
        self.lock().library.import(&text)
    }

    pub fn export_preset(&self, id: &str, path: &Path) -> Res {
        store::write(path, &self.preset(id)?.to_json())
    }

    pub fn measure(&self, p: Value) -> Res<trace::Cost> {
        let p = Preset::parse(&p.to_string()).map_err(|e| e.first().map(|i| i.to_string()).unwrap_or_default())?;
        let q = self.lock().settings.audio.latency.quality();
        Ok(trace::measure(&p, q))
    }

    pub fn trace(&self, p: Value) -> Res<Vec<i8>> {
        Preset::parse(&p.to_string()).map(|p| trace::trace(&p)).map_err(|e| e.first().map(|i| i.to_string()).unwrap_or_default())
    }

    pub fn timeline(&self, id: &str) -> Res<Timeline> {
        let t = self.preset(id)?;
        if t.kind != Kind::Timeline {
            return Err("Not a timeline preset.".into());
        }
        Ok(trace::timeline(&t))
    }

    // Routing

    pub fn devices(&self) -> DeviceList {
        self.engine.devices()
    }

    /// Creates Voxform's own virtual microphone where the platform allows it, and selects it.
    pub fn create_route(&self) -> Res {
        managed::create()?;
        let list = self.devices();
        let d =
            list.outputs.iter().find(|d| d.managed).ok_or("The virtual microphone was created but does not appear in the device list.")?;
        self.change(|s| s.audio.route = Some(DeviceRef { id: d.id.clone(), name: d.name.clone() }));
        Ok(())
    }

    pub fn remove_route(&self) -> Res {
        let managed = self.settings().audio.route.is_some_and(|r| r.name == platform::MANAGED_SINK_LABEL);
        if managed {
            self.change(|s| s.audio.route = None);
            self.engine.settle();
        }
        managed::remove()
    }

    /// Opens VB-Audio's setup for VB-CABLE. `Ok(false)` means that the cable is not there yet: the
    /// setup was closed, or Windows has to restart first.
    pub fn set_up_cable(&self) -> Res<bool> {
        let _one = self.installing.try_lock().map_err(|_| "The setup is already open.")?;
        let os = defaults::System;
        if cable::find(&self.devices()).is_none() {
            let zip = cable::fetch(self.net.as_ref())?;
            let dir = std::env::temp_dir().join(format!("voxform-vb-cable-{}", std::process::id()));
            let ran = cable::unpack(&zip, &dir).and_then(|setup| {
                let before = cable::Before::note(&self.dir, &os)?;
                *self.before_cable.lock().unwrap() = Some((before, Instant::now()));
                defaults::run_elevated(&setup, "")
            });
            let _ = std::fs::remove_dir_all(&dir);
            if ran != Ok(true) {
                *self.before_cable.lock().unwrap() = None;
                cable::Before::forget(&self.dir);
                return ran.and(Err("The setup was not allowed to start, so nothing has changed.".into()));
            }
            let t = Instant::now();
            while cable::find(&self.devices()).is_none() {
                if t.elapsed() > Duration::from_secs(10) {
                    return Ok(false);
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        let list = self.devices();
        if let Some((b, _)) = self.before_cable.lock().unwrap().take() {
            b.restore(&self.dir, &os, &list);
        }
        let Some(d) = cable::find(&list) else { return Ok(false) };
        self.change(|s| {
            let usable = |r: &DeviceRef| list.outputs.iter().any(|o| o.virtual_route.is_some() && (o.id == r.id || o.name == r.name));
            if !s.audio.route.as_ref().is_some_and(usable) {
                s.audio.route = Some(DeviceRef { id: d.id.clone(), name: d.name.clone() });
            }
        });
        Ok(true)
    }

    /// The cable may only appear after a restart of Windows.
    fn put_back_after_cable(&self) {
        let Ok(mut b) = self.before_cable.try_lock() else { return };
        // While the setup is open, set_up_cable takes care of this.
        if b.as_ref().is_none_or(|b| b.1.elapsed() < Duration::from_secs(3)) || self.installing.try_lock().is_err() {
            return;
        }
        let list = self.devices();
        if cable::find(&list).is_some() {
            if let Some((b, _)) = b.take() {
                b.restore(&self.dir, &defaults::System, &list);
            }
        } else if let Some(b) = b.as_mut() {
            b.1 = Instant::now();
        }
    }

    /// Keeps the system's default microphone in line with the settings.
    fn follow(&self) {
        let s = self.settings();
        let mut e = self.everywhere();
        let mic = s.audio.input.as_ref().map(|d| d.id.clone());
        let route = s.audio.route.filter(|_| s.everywhere && s.audio.running);
        let Some(route) = route else {
            e.release(mic.as_deref());
            e.state = if s.everywhere { everywhere::State::Waiting } else { everywhere::State::Off };
            return;
        };
        let settled = e.settled(&route.id);
        if settled && !e.due() {
            return;
        }
        // A route that is lost for a moment changes nothing: silence is better than the real voice.
        if !settled && self.engine.status().route.state != UnitState::Live {
            e.state = everywhere::State::Waiting;
            return;
        }
        let list = std::cell::LazyCell::new(|| self.devices());
        let mut mic = mic;
        if mic.is_none() {
            if let Some(d) = e.real_microphone(&list) {
                mic = Some(d.id.clone());
                self.change(|s| s.audio.input = Some(DeviceRef { id: d.id.clone(), name: d.name.clone() }));
                self.engine.settle();
            }
        }
        if settled {
            e.check(|| self.devices());
            return;
        }
        let out = list.outputs.iter().find(|d| d.id == route.id).or_else(|| list.outputs.iter().find(|d| d.name == route.name));
        let far = out.and_then(|o| o.capture.as_ref()).and_then(|c| list.inputs.iter().find(|i| i.name == *c));
        e.take(&route.id, far.map(|d| (d.id.as_str(), d.name.as_str())), mic.as_deref(), &list);
    }

    /// For the end of the program: the old default microphone comes back and settings are written.
    pub fn close(&self) {
        let mic = self.settings().audio.input.map(|d| d.id);
        self.everywhere().close(mic.as_deref());
        self.flush();
    }

    pub fn verify_route(&self) -> Verification {
        self.engine.settle();
        self.engine.verify_route()
    }

    // Soundboard

    pub fn board(&self) -> Board {
        let i = self.lock();
        Board { sounds: i.sounds.board.sounds.clone(), collections: i.sounds.board.collections.clone() }
    }

    pub fn with_sounds<T>(&self, f: impl FnOnce(&mut Soundboard) -> Res<T>) -> Res<T> {
        f(&mut self.lock().sounds)
    }

    pub fn delete_sound(&self, id: u32) -> Res {
        self.engine.stop_sound(id);
        self.lock().sounds.delete(id)?;
        self.change(|s| {
            s.hotkeys.map.remove(&format!("sound:{id}"));
        });
        Ok(())
    }

    pub fn play_sound(&self, id: u32) -> Res {
        let s = self.engine.status();
        if !s.audible() {
            return Err("Nothing is open to play into. Turn Voxform on and choose a route, or turn on Hear yourself.".into());
        }
        let play = self.lock().sounds.prepare(id)?;
        if play.route == voxform_dsp::SoundRoute::Monitor && s.monitor.state != UnitState::Live {
            return Err("This sound only plays in your headphones. Turn on Hear yourself first.".into());
        }
        self.engine.play(play);
        Ok(())
    }

    // Packs

    /// Fetches the pack index. Only called when the user asks or has enabled automatic checks.
    pub fn check_packs(&self) -> Res<News> {
        let index = packs::fetch_index(self.net.as_ref())?;
        self.lock().index = Some(index);
        self.change(|s| s.updates.last_check = Some(now()));
        Ok(self.news())
    }

    pub fn news(&self) -> News {
        let i = self.lock();
        let index = i.index.clone().unwrap_or_default();
        let have = packs::installed(&self.dir.join("packs"));
        let r = match i.settings.updates.channel {
            settings::Channel::Stable => index.app.stable.clone(),
            settings::Channel::Preview => index.app.preview.clone().or(index.app.stable.clone()),
        };
        News {
            installed: index
                .packs
                .iter()
                .filter(|p| have.iter().any(|h| h.official && h.id == p.id && h.version == p.version))
                .map(|p| p.id.clone())
                .collect(),
            app_update: r.filter(|r| packs::newer(&r.version, VERSION)),
            index,
        }
    }

    pub fn wants_automatic_check(&self) -> bool {
        let u = self.settings().updates;
        u.automatic && u.last_check.is_none_or(|t| now().saturating_sub(t) > 24 * 3600)
    }

    pub fn install_pack(&self, id: &str) -> Res<usize> {
        let l = self.lock().index.as_ref().and_then(|i| i.packs.iter().find(|p| p.id == id).cloned()).ok_or("Check for packs first.")?;
        let pack = packs::install(self.net.as_ref(), &l, &self.dir.join("packs"))?;
        self.lock().library.add_pack(&pack);
        self.reapply();
        Ok(pack.presets.len())
    }

    /// Adds a pack file from elsewhere. Its presets are marked as community content.
    pub fn import_pack(&self, path: &Path) -> Res<usize> {
        let size = std::fs::metadata(path).map_err(|e| format!("Could not open the file: {e}"))?.len();
        if size > packs::MAX_PACK {
            return Err("The pack is larger than 2 MB.".into());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Could not open the file: {e}"))?;
        let pack = packs::import(&bytes, &self.dir.join("packs"))?;
        let mut i = self.lock();
        i.library.add_pack(&pack);
        Ok(pack.presets.iter().filter(|p| i.library.origin(&p.id) == Some(Origin::Community)).count())
    }

    fn reapply(&self) {
        let i = self.lock();
        self.voice(&i);
        self.space(&i);
    }

    // Data

    pub fn export_settings(&self, path: &Path) -> Res {
        let i = self.lock();
        let presets: Vec<Value> = i
            .library
            .cards()
            .iter()
            .filter(|c| c.origin == Origin::User)
            .filter_map(|c| serde_json::from_str(&i.library.get(&c.id)?.to_json()).ok())
            .collect();
        store::save(path, &json!({ "voxform_backup": 1, "settings": i.settings, "presets": presets }))
    }

    /// Restores a backup. The devices stay as they are when the backup's devices do not exist here;
    /// the engine then reports them as missing rather than picking others.
    pub fn import_settings(&self, path: &Path) -> Res<usize> {
        let bad = || "This is not a Voxform backup.".to_string();
        let text = std::fs::read_to_string(path).map_err(|_| bad())?;
        let mut v: Value = serde_json::from_str(&text).map_err(|_| bad())?;
        if v.get("voxform_backup").and_then(Value::as_u64) != Some(1) {
            return Err(bad());
        }
        let mut s = v.get_mut("settings").map(Value::take).ok_or_else(bad)?;
        settings::migrate(&mut s);
        let mut s: Settings = serde_json::from_value(s).map_err(|_| bad())?;
        // Restoring a file must never switch on a microphone.
        s.audio.running = false;
        let mut n = 0;
        for p in v.get("presets").and_then(Value::as_array).into_iter().flatten() {
            if let Ok(p) = Preset::parse(&p.to_string()) {
                let mut i = self.lock();
                if i.library.get(&p.id) != Some(&p) {
                    i.library.save(p)?;
                    n += 1;
                }
            }
        }
        let mut i = self.lock();
        self.apply(&mut i, s);
        Ok(n)
    }

    /// Settings always go back to defaults; presets and sounds only if asked. Virtual cables and
    /// other software are never touched.
    pub fn factory_reset(&self, presets: bool, sounds: bool) -> Res {
        self.engine.stop_all_sounds();
        let mut i = self.lock();
        i.draft = None;
        if presets {
            i.library.remove_all_user()?;
        }
        if sounds {
            i.sounds.clear()?;
        }
        self.apply(&mut i, Settings::default());
        Ok(())
    }
}

impl Inner {
    /// Falls back to the normal voice if the selected preset is gone. Pins are kept, because the
    /// pack they belong to may come back.
    fn repair(&mut self) {
        let ok = |id: &str, space: bool| self.library.get(id).is_some_and(|p| (p.kind == Kind::Soundspace) == space);
        if !ok(&self.settings.active.voice, false) {
            self.settings.active.voice = DEFAULT_VOICE.into();
        }
        if self.settings.active.space.as_deref().is_some_and(|s| !ok(s, true)) {
            self.settings.active.space = None;
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.close();
    }
}
