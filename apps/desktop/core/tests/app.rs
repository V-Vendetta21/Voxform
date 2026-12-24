//! Behaviour of the app state without any window or audio device.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Mutex,
    },
};
use voxform_app::{
    library::Origin,
    packs::{hex, Fetch, SOURCE},
    settings::{Settings, DEFAULT_VOICE, TIMELINE},
    App, Res,
};
use voxform_dsp::Kind;

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("voxform-app-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&d).unwrap();
        Self(d)
    }
    fn app(&self) -> App {
        App::new(self.0.clone(), Box::new(Offline))
    }
    fn file(&self, name: &str, text: impl AsRef<[u8]>) -> PathBuf {
        let p = self.0.join(name);
        fs::write(&p, text).unwrap();
        p
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Offline;
impl Fetch for Offline {
    fn get(&self, _: &str, _: u64) -> Res<Vec<u8>> {
        Err("offline".into())
    }
}

#[derive(Clone, Default)]
struct Site(std::sync::Arc<Mutex<HashMap<String, Vec<u8>>>>);
impl Fetch for Site {
    fn get(&self, url: &str, limit: u64) -> Res<Vec<u8>> {
        assert!(url.starts_with("https://raw.githubusercontent.com/V-Vendetta21/Voxform/"), "{url}");
        let b = self.0.lock().unwrap().get(url).cloned().ok_or("not found")?;
        if b.len() as u64 > limit {
            Err("too large".into())
        } else {
            Ok(b)
        }
    }
}

fn preset(id: &str, version: &str, pitch: f32) -> Value {
    json!({ "schema": 1, "kind": "voice", "id": id, "version": version, "name": "Test", "description": "", "category": "character",
            "engine": 1, "author": "T", "license": "CC0-1.0", "chain": [{ "stage": "voice", "params": { "pitch": pitch } }] })
}

fn pitch(app: &App, id: &str) -> f32 {
    app.preset(id).unwrap().resolve(1.0)[0].values[0]
}

#[test]
fn settings_survive_a_restart_and_a_damaged_file() {
    let d = Dir::new();
    let app = d.app();
    app.patch(json!({ "audio": { "monitor_level": 0.4, "cleanup": { "gate": true } }, "overlay": { "enabled": true, "position": [40, 9] }, "onboarded": true })).unwrap();
    app.select("core.abyss").unwrap();
    app.select("space.cave").unwrap();
    drop(app);

    let app = d.app();
    let s = app.settings();
    assert_eq!((s.audio.monitor_level, s.audio.cleanup.gate, s.overlay.position), (0.4, true, Some((40, 9))));
    assert_eq!((s.active.voice.as_str(), s.active.space.as_deref()), ("core.abyss", Some("space.cave")));
    assert!(app.snapshot().notice.is_none());
    drop(app);

    let text = fs::read_to_string(d.0.join("settings.json")).unwrap();
    d.file("settings.json", &text[..text.len() / 2]);
    let app = d.app();
    assert_eq!(app.settings(), Settings::default());
    assert!(app.snapshot().notice.unwrap().contains("damaged"));
    assert!(d.0.join("settings.damaged.json").exists(), "the old file is kept");
}

#[test]
fn old_settings_are_migrated() {
    let d = Dir::new();
    d.file("settings.json", r#"{ "schema": 1, "favourites": ["core.giant"], "overlay": { "scale": 1.4, "enabled": true } }"#);
    let s = d.app().settings();
    assert_eq!(s.pins, ["core.giant"]);
    assert_eq!(serde_json::to_value(&s.overlay).unwrap()["size"], "large");
    assert_eq!(s.schema, 2);
}

#[test]
fn patches_are_checked_and_limited() {
    let d = Dir::new();
    let app = d.app();
    app.patch(json!({ "audio": { "trim_db": 500, "output_db": 3.5 }, "overlay": { "opacity": 0 }, "active": { "age": 7 } })).unwrap();
    let s = app.settings();
    assert_eq!((s.audio.trim_db, s.audio.output_db, s.overlay.opacity, s.active.age), (24.0, 3.5, 0.35, 10.0));
    assert!(app.patch(json!({ "audio": { "muted": "yes" } })).is_err());
    assert!(app.patch(json!({ "active": { "voice": "core.nope" } })).is_ok());
    assert_eq!(app.settings().active.voice, DEFAULT_VOICE, "unknown voices fall back to the plain one");
    app.patch(json!({ "active": { "space": "space.cave" } })).unwrap();
    app.patch(json!({ "active": { "space": null } })).unwrap();
    assert_eq!(app.settings().active.space, None);
}

#[test]
fn actions_toggle_step_and_select() {
    let d = Dir::new();
    let app = d.app();
    assert!(!app.settings().audio.running, "no device is opened before the user asks");
    app.patch(json!({ "pins": ["core.deep", "space.cave", "core.giant", TIMELINE, "core.gone"] })).unwrap();
    let voice = || app.settings().active.voice;
    for want in ["core.deep", "core.giant", TIMELINE, "core.deep"] {
        app.action("next").unwrap();
        assert_eq!(voice(), want);
    }
    app.action("previous").unwrap();
    assert_eq!(voice(), TIMELINE);
    app.action("pin2").unwrap();
    assert_eq!(app.settings().active.space.as_deref(), Some("space.cave"));
    app.action("pin2").unwrap();
    assert_eq!(app.settings().active.space, None, "a second press turns the space off");
    app.action("pin9").unwrap();
    assert_eq!(app.settings().recent[0], TIMELINE);

    app.action("mute").unwrap();
    app.action("bypass").unwrap();
    assert!(app.settings().audio.muted && app.settings().audio.bypass);
    app.action("normal").unwrap();
    assert_eq!(voice(), DEFAULT_VOICE);
    app.action("overlay").unwrap();
    assert!(app.settings().overlay.enabled && app.settings().overlay.visible);
    app.action("overlay").unwrap();
    assert!(app.settings().overlay.enabled && !app.settings().overlay.visible);
    assert!(app.action("format_disk").is_err());
}

#[test]
fn shortcuts_report_conflicts() {
    let d = Dir::new();
    let app = d.app();
    let e = app.set_shortcut("monitor", Some("Ctrl+Shift+F9")).unwrap_err();
    assert!(e.contains("Bypass"), "{e}");
    assert!(app.set_shortcut("monitor", Some("K")).is_err());
    assert_eq!(app.set_shortcut("monitor", Some("ctrl+shift+KeyK")).unwrap(), None);
    assert!(app.set_shortcut("monitor", Some("Ctrl+Alt+K")).unwrap().is_some(), "caution");
    app.set_shortcut("bypass", None).unwrap();
    app.set_shortcut("monitor", Some("Ctrl+Shift+F9")).unwrap();
    app.reset_shortcuts();
    assert_eq!(app.settings().hotkeys.map["bypass"], "Ctrl+Shift+F9");
    assert!(!app.settings().hotkeys.map.contains_key("monitor"));
}

#[test]
fn user_presets_can_be_made_saved_shared_and_deleted() {
    let d = Dir::new();
    let app = d.app();
    let mut p = serde_json::to_value(app.preset("core.deep").unwrap()).unwrap();
    p["name"] = "Night Shift!".into();
    let id = app.save_preset(p.clone(), true).unwrap();
    assert_eq!(id, "user.night-shift");
    assert_eq!(app.preset("core.deep").unwrap().name, "Deep", "the original is untouched");
    assert_eq!(app.settings().active.voice, id);
    // Saving the user's own preset again updates it, saving a bundled one always makes a copy.
    p["id"] = id.clone().into();
    p["description"] = "Second".into();
    assert_eq!(app.save_preset(p.clone(), false).unwrap(), id);
    assert_eq!(app.preset(&id).unwrap().description, "Second");
    p["id"] = "core.deep".into();
    assert_eq!(app.save_preset(p, false).unwrap(), "user.night-shift-2");

    let out = d.0.join("share.json");
    app.export_preset(&id, &out).unwrap();
    assert_eq!(app.import_preset(&out).unwrap(), "user.night-shift-3");
    for bad in ["{", "{}", r#"{"schema":99}"#, &preset("a.b", "1.0.0", 900.0).to_string()] {
        assert!(app.import_preset(&d.file("bad.json", bad)).is_err(), "{bad}");
    }
    assert!(app.import_preset(&d.file("big.json", vec![b' '; 100_000])).is_err());

    app.patch(json!({ "pins": [id, "core.deep"] })).unwrap();
    app.delete_preset(&id).unwrap();
    assert_eq!((app.settings().active.voice.as_str(), app.settings().pins.len()), (DEFAULT_VOICE, 1));
    assert!(app.delete_preset("core.deep").is_err());
    drop(app);
    let app = d.app();
    assert!(app.preset("user.night-shift-2").is_ok(), "still there after a restart");
    assert!(app.preset(&id).is_err());
}

#[test]
fn drafts_play_without_being_saved() {
    let d = Dir::new();
    let app = d.app();
    let good = preset("draft.x", "1.0.0", 5.0);
    assert!(app.draft(Some(good.clone())).is_empty());
    assert!(app.snapshot().drafting);
    let issues = app.draft(Some(preset("draft.x", "1.0.0", 500.0)));
    assert_eq!(issues[0].at, "/chain/0/params/pitch");
    assert!(app.snapshot().drafting, "the last valid draft stays audible");
    app.select("core.giant").unwrap();
    assert!(!app.snapshot().drafting);
    app.draft(Some(good));
    app.draft(None);
    assert!(!app.snapshot().drafting);
    assert!(!app.cards().iter().any(|c| c.id == "draft.x"));
}

#[test]
fn timeline_positions_become_voices() {
    let d = Dir::new();
    let app = d.app();
    assert!(app.save_age("Nope").is_err(), "needs the Timeline to be active");
    app.patch(json!({ "active": { "voice": TIMELINE, "age": 70, "intensity": 0.5 } })).unwrap();
    let id = app.save_age("Grandmaster").unwrap();
    let full = app.preset(TIMELINE).unwrap().at_age(70.0);
    let (a, b) = (app.preset(&id).unwrap().resolve(1.0), full.resolve(0.5));
    for (x, y) in a.iter().flat_map(|r| &r.values).zip(b.iter().flat_map(|r| &r.values)) {
        assert!((x - y).abs() < 1e-3, "sounds the same: {x} {y}");
    }
    let t = app.timeline(TIMELINE).unwrap();
    let c = t.curves.iter().find(|c| c.key == "voice.pitch").unwrap();
    assert_eq!(c.values.len(), 91);
    assert!((c.values[60] - full.resolve(1.0)[0].values[0]).abs() < 1e-3);
    assert!(app.timeline("core.deep").is_err());
}

fn publish(site: &Site, id: &str, version: &str, presets: Vec<Value>, tamper: bool) {
    let mut body = json!({ "schema": 1, "id": id, "version": version, "title": "Week", "presets": presets }).to_string().into_bytes();
    let listing = json!({ "schema": 1, "app": { "stable": { "version": "9.0.0", "url": "https://evil.example/voxform.exe" }, "preview": { "version": "9.1.0", "url": "https://github.com/V-Vendetta21/Voxform/releases/tag/v9.1.0" } },
        "packs": [{ "id": id, "version": version, "title": "Week", "published": "2026-12-24", "notes": "", "engine": 1, "file": format!("packs/{id}.json"),
        "sha256": hex(Sha256::digest(&body)), "bytes": body.len(), "presets": [] }, { "id": "../../etc", "version": "1", "title": "", "published": "", "notes": "", "engine": 1, "file": "../x.json", "sha256": "", "bytes": 5, "presets": [] }] });
    if tamper {
        let at = body.len() - 40;
        body[at] ^= 1;
    }
    let mut m = site.0.lock().unwrap();
    m.insert(format!("{SOURCE}index.json"), listing.to_string().into_bytes());
    m.insert(format!("{SOURCE}packs/{id}.json"), body);
}

#[test]
fn packs_are_verified_and_never_take_voices_away() {
    let d = Dir::new();
    let site = Site::default();
    let app = App::new(d.0.clone(), Box::new(site.clone()));
    assert!(app.install_pack("w1").is_err(), "nothing without an index");

    publish(&site, "w1", "1.0.0", vec![preset("weekly.fog", "1.0.0", 3.0), preset("core.deep", "1.1.0", -6.0)], true);
    let news = app.check_packs().unwrap();
    assert_eq!(news.index.packs.len(), 1, "the malformed listing is dropped");
    assert!(news.app_update.is_none(), "download links outside the project are ignored");
    app.patch(json!({ "updates": { "channel": "preview" } })).unwrap();
    assert_eq!(app.news().app_update.unwrap().version, "9.1.0");
    assert!(app.install_pack("w1").unwrap_err().contains("checksum"));
    assert!(app.preset("weekly.fog").is_err());

    publish(&site, "w1", "1.0.0", vec![preset("weekly.fog", "1.0.0", 3.0), preset("core.deep", "1.1.0", -6.0)], false);
    app.check_packs().unwrap();
    assert_eq!(app.install_pack("w1").unwrap(), 2);
    assert_eq!(app.news().installed, ["w1"]);
    assert_eq!((pitch(&app, "weekly.fog"), pitch(&app, "core.deep")), (3.0, -6.0), "official packs may update a bundled voice");

    // One bad preset refuses the whole pack.
    publish(&site, "w2", "1.0.0", vec![preset("weekly.ok", "1.0.0", 1.0), preset("weekly.bad", "1.0.0", 99.0)], false);
    app.check_packs().unwrap();
    assert!(app.install_pack("w2").unwrap_err().contains("weekly.bad"));

    // Offline afterwards: everything installed is still there, also after a restart.
    site.0.lock().unwrap().clear();
    assert!(app.check_packs().is_err());
    drop(app);
    let app = d.app();
    assert_eq!(pitch(&app, "weekly.fog"), 3.0);
}

/// The files in `releases/` are what people download, so they must pass the app's own checks.
#[test]
fn published_packs_install() {
    let releases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../releases");
    let d = Dir::new();
    let site = Site::default();
    let app = App::new(d.0.clone(), Box::new(site.clone()));
    let put = |name: &str| site.0.lock().unwrap().insert(format!("{SOURCE}{name}"), fs::read(releases.join(name)).unwrap());
    put("index.json");
    let packs = app.check_packs().unwrap().index.packs;
    assert!(!packs.is_empty());
    for p in packs {
        put(&p.file);
        assert_eq!(app.install_pack(&p.id).unwrap(), p.presets.len(), "{}", p.id);
        for x in p.presets {
            app.select(&x.id).unwrap_or_else(|e| panic!("{}: {e}", x.id));
        }
    }
}

#[test]
fn community_packs_cannot_pose_as_official() {
    let d = Dir::new();
    let app = d.app();
    let pack = |presets: Vec<Value>| {
        json!({ "schema": 1, "id": "friends", "version": "1.0.0", "title": "F", "official": true, "presets": presets }).to_string()
    };
    let n =
        app.import_pack(&d.file("p.json", pack(vec![preset("friends.one", "1.0.0", 2.0), preset("core.deep", "9.0.0", 12.0)]))).unwrap();
    assert_eq!(n, 1);
    assert_ne!(pitch(&app, "core.deep"), 12.0);
    assert_eq!(app.cards().iter().find(|c| c.id == "friends.one").unwrap().origin, Origin::Community);
    assert!(app.import_pack(&d.file("q.json", pack(vec![preset("user.mine", "1.0.0", 2.0)]))).is_err());
    assert!(app.import_pack(&d.file("r.json", "MZ\u{0}\u{1}")).is_err());
}

fn wav(seconds: f32) -> Vec<u8> {
    let n = (seconds * 8000.0) as u32;
    let mut b = b"RIFF".to_vec();
    b.extend((36 + n * 2).to_le_bytes());
    b.extend(b"WAVEfmt ");
    for v in [16u32, 0x0001_0001, 8000, 16_000, 0x0010_0002] {
        b.extend(v.to_le_bytes());
    }
    b.extend(b"data");
    b.extend((n * 2).to_le_bytes());
    (0..n).for_each(|i| b.extend((((i as f32 * 0.3).sin() * 9000.0) as i16).to_le_bytes()));
    b
}

#[test]
fn soundboard_copies_edits_and_cleans_up() {
    let d = Dir::new();
    let app = d.app();
    let file = d.file("Door bell.wav", wav(1.0));
    let c = app.with_sounds(|s| s.add_collection("Doors")).unwrap();
    let id = app.with_sounds(|s| s.import(&file, Some(c))).unwrap();
    fs::remove_file(&file).unwrap();
    let mut s = app.board().sounds[0].clone();
    assert_eq!((s.name.as_str(), s.collection, s.end), ("Door bell", Some(c), 1.0));
    (s.start, s.end, s.volume, s.file) = (0.9, 0.2, 7.0, "../../secret".into());
    app.with_sounds(|b| b.update(s)).unwrap();
    let s = app.board().sounds[0].clone();
    assert!(s.start < s.end && s.volume == 1.5 && s.file == format!("{id}.wav"), "{s:?}");
    let play = app.with_sounds(|b| b.prepare(id)).unwrap();
    assert!(play.start < play.end && play.end <= play.data.len());
    assert!(app.play_sound(id).unwrap_err().contains("Nothing is open"));

    assert!(app.with_sounds(|s| s.import(&d.file("x.wav", "nonsense"), None)).is_err());
    assert!(app.with_sounds(|s| s.import(&d.file("x.exe", "MZ"), None)).is_err());
    assert_eq!(app.board().sounds.len(), 1);

    app.set_shortcut(&format!("sound:{id}"), Some("Ctrl+Shift+1")).unwrap();
    app.with_sounds(|s| s.delete_collection(c)).unwrap();
    assert_eq!(app.board().sounds[0].collection, None);
    app.delete_sound(id).unwrap();
    assert!(!d.0.join(format!("sounds/{id}.wav")).exists());
    assert!(!app.settings().hotkeys.map.contains_key(&format!("sound:{id}")));
}

#[test]
fn backup_restores_everything_but_never_starts_the_microphone() {
    let (a, b) = (Dir::new(), Dir::new());
    let app = a.app();
    let id = app.save_preset(preset("x.y", "1.0.0", 4.0), true).unwrap();
    app.patch(json!({ "look": { "high_contrast": true }, "audio": { "monitor_level": 0.2 } })).unwrap();
    let file = a.0.join("backup.json");
    app.export_settings(&file).unwrap();
    let text = fs::read_to_string(&file).unwrap().replace("\"running\": false", "\"running\": true");
    let other = b.app();
    assert_eq!(other.import_settings(&b.file("in.json", text)).unwrap(), 1);
    let s = other.settings();
    assert!(s.look.high_contrast && !s.audio.running);
    assert_eq!((s.active.voice, pitch(&other, &id)), (id.clone(), 4.0));
    assert!(other.import_settings(&b.file("no.json", "{}")).is_err());

    other.factory_reset(false, false).unwrap();
    assert_eq!(other.settings(), Settings::default());
    assert!(other.preset(&id).is_ok(), "presets are kept unless asked");
    other.factory_reset(true, true).unwrap();
    assert!(other.preset(&id).is_err());
}

#[test]
fn library_meets_the_promise() {
    let d = Dir::new();
    let cards = d.app().cards();
    let n = |k| cards.iter().filter(|c| c.kind == k && !c.experimental).count();
    assert!(n(Kind::Voice) >= 24 && n(Kind::Soundspace) >= 8 && n(Kind::Timeline) == 1);
}
