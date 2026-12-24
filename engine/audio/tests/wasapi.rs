//! Real sound through Windows' own audio system: engine → VB-CABLE → a second engine that takes the
//! far end for its microphone. Needs VB-CABLE and one more output, so it only runs when asked for,
//! with `scripts/windows-sound.ps1`.
#![cfg(target_os = "windows")]

use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use voxform_audio::*;
use voxform_dsp::{library, Play, SoundRoute};

fn wait(e: &Engine, what: &str, f: impl Fn(&Status) -> bool) {
    let t = Instant::now();
    while !f(&e.status()) {
        assert!(t.elapsed().as_secs() < 10, "timed out waiting for: {what}\n{:#?}", e.status());
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn pick(d: &DeviceInfo) -> Option<DeviceRef> {
    Some(DeviceRef { id: d.id.clone(), name: d.name.clone() })
}

/// The playback side of VB-CABLE and its far end.
fn cable(list: &DeviceList) -> (&DeviceInfo, &DeviceInfo) {
    let near = list.outputs.iter().find(|d| d.virtual_route == Some("VB-CABLE") && d.capture.is_some()).expect("VB-CABLE");
    (near, list.inputs.iter().find(|d| Some(&d.name) == near.capture.as_ref()).unwrap())
}

#[test]
#[ignore = "needs VB-CABLE and blocked microphones, see scripts/windows-sound.ps1"]
fn a_blocked_microphone_is_explained() {
    let list = Engine::new().devices();
    let (near, far) = cable(&list);
    let e = Engine::new();
    e.configure(EngineConfig { running: true, route: pick(near), ..Default::default() });
    wait(&e, "the cable", |s| s.route.state == UnitState::Live);
    let v = e.verify_route();
    println!("{v:?}");
    assert!(!v.ok && v.message.contains("privacy"), "{v:?}");
    e.configure(EngineConfig { running: true, input: pick(far), ..Default::default() });
    wait(&e, "the refusal", |s| s.mic.reason == Some(Reason::Denied));
}

#[test]
#[ignore = "needs VB-CABLE, see scripts/windows-sound.ps1"]
fn live_path() {
    let list = Engine::new().devices();
    let (cable, far) = cable(&list);
    let other = list.outputs.iter().find(|d| d.virtual_route.is_none()).expect("a second output");

    // 1. Playback. The first engine has no microphone here; its sounds go to the cable all the same.
    let speaker = Engine::new();
    speaker.configure(EngineConfig { running: true, route: pick(cable), sound_level: 1.0, ..Default::default() });
    wait(&speaker, "the cable", |s| s.route.state == UnitState::Live);
    let v = speaker.verify_route();
    println!("{v:?}");
    assert!(v.ok, "{v:?}");

    // 2. The second engine listens to the far end like to any microphone.
    let person = Engine::new();
    person.configure(EngineConfig { running: true, input: pick(far), route: pick(other), ..Default::default() });
    wait(&person, "both devices", |s| s.mic.state == UnitState::Live && s.route.state == UnitState::Live);
    std::thread::sleep(Duration::from_millis(500));
    person.meters();
    std::thread::sleep(Duration::from_millis(300));
    let quiet = person.meters();
    assert!(quiet.mic < 0.001, "silence first, not {}", quiet.mic);

    let seconds = 24;
    let clip: Vec<f32> = (0..48_000 * seconds).map(|i| 0.3 * (std::f32::consts::TAU * 200.0 * i as f32 / 48_000.0).sin()).collect();
    let end = clip.len();
    speaker.play(Play { id: 1, data: Arc::new(clip), start: 0, end, gain: 1.0, route: SoundRoute::Direct });
    std::thread::sleep(Duration::from_millis(700));
    person.meters();
    std::thread::sleep(Duration::from_millis(300));
    let m = person.meters();
    println!("microphone {:.3}, output {:.3}, {:?}", m.mic, m.out, m.latency);
    assert!((0.2..0.4).contains(&m.mic), "the tone arrives at its own level, not {}", m.mic);
    assert!(m.out > 0.1 && (5.0..150.0).contains(&m.latency.total), "{m:?}");

    // 3. Voices change while it plays. The machine is virtual, so gaps are reported, not judged hard.
    let all = library::bundled();
    let before = person.meters().gaps;
    for i in 0..200 {
        person.set_voice(Some(&all[(i * 7) % 12]), 1.0);
        std::thread::sleep(Duration::from_millis(100));
        assert!(person.status().audible(), "{:#?}", person.status());
    }
    let m = person.meters();
    println!("20 s with 200 changes of voice: {} interruptions, load {:.1} %", m.gaps - before, m.load * 100.0);
    assert!(m.gaps - before < 20, "{m:?}");

    // 4. Off means that no device is open.
    person.configure(EngineConfig::default());
    wait(&person, "off", |s| s.mic.state == UnitState::Off && s.route.state == UnitState::Off);
}
