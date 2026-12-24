//! "Use Voxform in all applications" against the real system: these change the default microphone of
//! the computer they run on, so they only run when asked for, on Linux with `scripts/pulse-test.sh`
//! and on Windows with `scripts/windows-sound.ps1`.

use serde_json::json;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use voxform_app::{
    everywhere::{release_left_over, State},
    packs::Https,
    App,
};
use voxform_audio::UnitState;
use voxform_platform::defaults::{Defaults, Flow, System};

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("voxform-live-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        Self(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Lets the app do its regular work until something is true.
fn until(app: &App, what: &str, f: impl Fn(&App) -> bool) -> f32 {
    let t = Instant::now();
    while !f(app) {
        assert!(t.elapsed().as_secs() < 15, "timed out waiting for: {what}\n{:#?}\n{:#?}", app.snapshot(), app.devices());
        app.tick();
        std::thread::sleep(Duration::from_millis(50));
    }
    t.elapsed().as_secs_f32()
}

fn microphone() -> Vec<String> {
    System.get(Flow::Recording).unwrap()
}

/// From a normal state through everything that can happen to it. `mic` is the user's own.
fn walk(app: App, dir: &Dir, mic: &str, voxform: &str) {
    let all = |id: &str| microphone().iter().all(|m| m == id);
    let on = |a: &App| matches!(a.snapshot().everywhere, State::On { .. });
    assert!(all(mic), "{:?}", microphone());
    app.patch(json!({ "everywhere": true })).unwrap();
    until(&app, "waiting", |a| a.snapshot().everywhere == State::Waiting);
    assert!(all(mic), "nothing changes before the voice changer is on");

    app.patch(json!({ "audio": { "running": true } })).unwrap();
    let t = until(&app, "Voxform being the default microphone", on);
    println!("default microphone after {t:.2} s: {:?}", microphone());
    assert!(all(voxform), "{:?}", microphone());
    until(&app, "the route", |a| a.snapshot().status.route.state == UnitState::Live);

    app.patch(json!({ "audio": { "running": false } })).unwrap();
    until(&app, "the old microphone", |_| all(mic));
    app.patch(json!({ "audio": { "running": true } })).unwrap();
    until(&app, "Voxform again", on);
    app.patch(json!({ "everywhere": false })).unwrap();
    until(&app, "the old microphone", |_| all(mic));

    // The computer goes down in the middle of it.
    app.patch(json!({ "everywhere": true })).unwrap();
    until(&app, "Voxform again", on);
    release_left_over(&dir.0);
    assert!(all(voxform), "an open Voxform must be left alone");
    let note = dir.0.join("default-microphone.json");
    let copy = std::fs::read(&note).unwrap();
    app.close();
    assert!(all(mic) && !note.exists(), "closing brings the old microphone back");
    drop(app);
    std::fs::write(&note, copy).unwrap();
    for role in 0..microphone().len() {
        System.set(Flow::Recording, role, voxform).unwrap();
    }
    release_left_over(&dir.0);
    assert!(all(mic) && !note.exists(), "so does the clean-up after a crash");
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "changes the default microphone"]
fn programs_that_use_the_default_microphone_hear_voxform() {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    let pactl = |args: &[&str]| assert!(Command::new("pactl").args(args).output().unwrap().status.success(), "{args:?}");
    pactl(&["load-module", "module-null-sink", "sink_name=feed", "rate=48000"]);
    pactl(&[
        "load-module",
        "module-remap-source",
        "master=feed.monitor",
        "source_name=studio",
        "source_properties=device.description=Studio",
    ]);
    pactl(&["set-default-source", "studio"]);
    // The user's own microphone picks up a tone all the time.
    let mut tone = Command::new("pacat")
        .args(["--playback", "-d", "feed", "--format=float32le", "--rate=48000", "--channels=1"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = tone.stdin.take().unwrap();
    std::thread::spawn(move || {
        use std::io::Write;
        let second: Vec<u8> =
            (0..48_000).flat_map(|i| (0.25 * (std::f32::consts::TAU * 200.0 * i as f32 / 48_000.0).sin()).to_le_bytes()).collect();
        while pipe.write_all(&second).is_ok() {}
    });
    // A voice chat that has been open since before, and never picked a microphone.
    let mut chat = Command::new("parec")
        .args(["--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=20"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut heard = chat.stdout.take().unwrap();
    let mut listen = |seconds: f32| {
        let mut raw = vec![0u8; (seconds * 48_000.0) as usize * 4];
        heard.read_exact(&mut raw).unwrap();
        raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect::<Vec<_>>()
    };
    let peak = |x: &[f32]| x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(peak(&listen(3.0)) > 0.2, "the chat hears the real microphone first");

    let d = Dir::new();
    let app = App::new(d.0.clone(), Box::new(Https));
    app.create_route().unwrap();
    app.patch(json!({ "audio": { "running": true }, "everywhere": true })).unwrap();
    until(&app, "Voxform being the default microphone", |a| matches!(a.snapshot().everywhere, State::On { .. }));
    assert_eq!(app.settings().audio.input.unwrap().name, "Studio", "Voxform keeps listening to the real one");
    until(&app, "the microphone", |a| a.snapshot().status.mic.state == UnitState::Live);
    listen(1.5);
    let x = listen(1.0);
    println!("the open chat hears Voxform at {:.3}", peak(&x));
    assert!(peak(&x) > 0.05);
    app.patch(json!({ "audio": { "muted": true } })).unwrap();
    listen(1.5);
    let x = listen(1.0);
    assert!(peak(&x) < 0.001, "muted in Voxform means silent in the chat, not {}", peak(&x));
    app.patch(json!({ "audio": { "running": false, "muted": false, "input": null }, "everywhere": false })).unwrap();
    until(&app, "off", |a| a.snapshot().everywhere == State::Off);
    walk(app, &d, "studio", "voxform_mic");
    let _ = (tone.kill(), chat.kill(), tone.wait(), chat.wait());
    voxform_platform::managed::remove().unwrap();
}

/// The official package through the same steps as in the app, only without the click on "Install
/// Driver": `-i -h` is VB-Audio's own switch for that.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "installs a driver"]
fn the_cable_can_be_set_up() {
    use voxform_app::cable;
    let d = Dir::new();
    let app = App::new(d.0.clone(), Box::new(Https));
    assert!(cable::find(&app.devices()).is_none(), "there is a cable already");
    let setup = cable::unpack(&cable::fetch(&Https).unwrap(), &d.0.join("package")).unwrap();
    assert_eq!(voxform_platform::defaults::run_elevated(&setup, "-i -h"), Ok(true));
    until(&app, "the cable", |a| cable::find(&a.devices()).is_some());
    println!("{:#?}", app.devices());
    assert_eq!(app.set_up_cable(), Ok(true), "nothing to download now, only to choose");
    let route = app.settings().audio.route.unwrap();
    assert!(!route.name.contains("16"), "{route:?}");
}

/// Needs a second recording device to play the user's own microphone. In CI that is Voicemeeter.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "changes the default microphone"]
fn programs_that_use_the_default_microphone_hear_voxform() {
    use voxform_app::{cable, everywhere::raw};
    use voxform_audio::{DeviceRef, Engine, EngineConfig};
    let d = Dir::new();
    let app = App::new(d.0.clone(), Box::new(Https));
    let list = app.devices();
    let mic = list.inputs.iter().find(|i| i.name.starts_with("Voicemeeter Out")).expect("a stand-in for the user's microphone");
    let route = cable::find(&list).expect("VB-CABLE");
    let far = list.inputs.iter().find(|i| Some(&i.name) == route.capture.as_ref()).unwrap();
    for role in 0..3 {
        System.set(Flow::Recording, role, raw(&mic.id)).unwrap();
    }
    assert_eq!(app.set_up_cable(), Ok(true));
    app.patch(json!({ "audio": { "running": true, "input": { "id": mic.id, "name": mic.name } }, "everywhere": true })).unwrap();
    until(&app, "Voxform being the default microphone", |a| matches!(a.snapshot().everywhere, State::On { .. }));
    let once = std::process::Command::new("reg")
        .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce", "/v", "Voxform"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&once.stdout).contains("--release-microphone"), "{once:?}");

    // Another program that records whatever the default microphone is.
    let chat = Engine::new();
    let elsewhere = list.outputs.iter().find(|o| o.virtual_route.is_none()).unwrap();
    let hears = Some(DeviceRef { id: elsewhere.id.clone(), name: elsewhere.name.clone() });
    chat.configure(EngineConfig { running: true, route: hears, ..Default::default() });
    until(&app, "the chat", |_| chat.status().mic.state == UnitState::Live);
    assert_eq!(chat.status().mic.device.as_ref(), Some(&far.name));
    let v = app.verify_route();
    assert!(v.ok, "{v:?}");
    println!("{v:?}");
    drop(chat);

    app.patch(json!({ "audio": { "running": false }, "everywhere": false })).unwrap();
    until(&app, "off", |a| a.snapshot().everywhere == State::Off);
    walk(app, &d, raw(&mic.id), raw(&far.id));
}
