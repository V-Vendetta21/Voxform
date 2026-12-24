//! End-to-end checks against a real sound server: device → engine → virtual microphone → another
//! process. They load and unload PulseAudio modules, so they only run when asked for:
//!
//! ```sh
//! scripts/pulse-test.sh
//! ```
#![cfg(target_os = "linux")]

use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::{Duration, Instant},
};
use voxform_audio::{platform::managed, *};
use voxform_dsp::{library, Play, SoundRoute};

fn pactl(args: &[&str]) -> String {
    let o = Command::new("pactl").args(args).output().expect("pactl");
    assert!(o.status.success(), "pactl {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn load_mic(name: &str, label: &str, feed: &str) -> String {
    pactl(&[
        "load-module",
        "module-remap-source",
        &format!("master={feed}.monitor"),
        &format!("source_name={name}"),
        &format!("source_properties=\"device.description='{label}'\""),
    ])
}

/// A continuous tone played into a sink by another process.
struct Tone(Child);
impl Tone {
    fn new(sink: &str, hz: f32) -> Self {
        let mut c = Command::new("pacat")
            .args(["--playback", "-d", sink, "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=30"])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = c.stdin.take().unwrap();
        std::thread::spawn(move || {
            use std::io::Write;
            let mut n = 0u64;
            loop {
                let b: Vec<u8> = (0..480)
                    .flat_map(|i| (0.25 * (std::f32::consts::TAU * hz * ((n + i) % 48_000) as f32 / 48_000.0).sin()).to_le_bytes())
                    .collect();
                n += 480;
                if pipe.write_all(&b).is_err() {
                    return;
                }
            }
        });
        Self(c)
    }
}
impl Drop for Tone {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Records with a separate program, the way a voice chat would.
struct Recorder(Child);
impl Recorder {
    /// Returns when sound arrives. An idle null device sleeps for up to two seconds, so the program
    /// being started says nothing.
    fn start(source: &str) -> Self {
        let c = Command::new("parec")
            .args(["-d", source, "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=20"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut r = Self(c);
        r.take(0.01);
        r
    }
    fn take(&mut self, seconds: f32) -> Vec<f32> {
        let mut raw = vec![0u8; (seconds * 48_000.0) as usize * 4];
        self.0.stdout.as_mut().unwrap().read_exact(&mut raw).unwrap();
        raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn record(source: &str, seconds: f32) -> Vec<f32> {
    Recorder::start(source).take(seconds)
}

/// Average over 50 ms windows: clock correction shifts phase slowly, which a long window would
/// mistake for a missing tone.
fn level(x: &[f32], hz: f32) -> f32 {
    let w = x.as_chunks::<2400>().0.iter().map(|c| level_in(c, hz)).collect::<Vec<_>>();
    w.iter().sum::<f32>() / w.len() as f32
}

fn level_in(x: &[f32], hz: f32) -> f32 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        let p = std::f64::consts::TAU * hz as f64 * i as f64 / 48_000.0;
        s += *v as f64 * p.sin();
        c += *v as f64 * p.cos();
    }
    (2.0 * (s * s + c * c).sqrt() / x.len() as f64) as f32
}

/// Longest run of near silence, in milliseconds.
fn longest_gap(x: &[f32]) -> f32 {
    let (mut run, mut max) = (0, 0);
    for v in x {
        run = if v.abs() < 0.002 { run + 1 } else { 0 };
        max = max.max(run);
    }
    max as f32 / 48.0
}

fn wait(e: &Engine, what: &str, secs: f32, f: impl Fn(&Status) -> bool) -> f32 {
    let t = Instant::now();
    while !f(&e.status()) {
        assert!(t.elapsed().as_secs_f32() < secs, "timed out waiting for: {what}\n{:#?}", e.status());
        std::thread::sleep(Duration::from_millis(20));
    }
    t.elapsed().as_secs_f32()
}

fn device(list: &[DeviceInfo], name: &str) -> Option<DeviceRef> {
    let d = list.iter().find(|d| d.name == name).unwrap_or_else(|| panic!("{name} is missing: {list:#?}"));
    Some(DeviceRef { id: d.id.clone(), name: d.name.clone() })
}

#[test]
#[ignore = "needs a private PulseAudio server, see scripts/pulse-test.sh"]
fn live_path() {
    pactl(&[
        "load-module",
        "module-null-sink",
        "sink_name=speakers",
        "rate=44100",
        "sink_properties=\"device.description='Desk Speakers'\"",
    ]);
    pactl(&["load-module", "module-null-sink", "sink_name=feed", "sink_properties=\"device.description='Feed'\""]);
    let mut mic_module = load_mic("usbmic", "Studio Mic", "feed");
    pactl(&["set-default-sink", "speakers"]);
    pactl(&["set-default-source", "usbmic"]);
    let _tone = Tone::new("feed", 440.0);

    let e = Engine::new();
    managed::remove().unwrap();
    assert!(e.verify_route().message.contains("not open"));
    managed::create().unwrap();
    managed::create().expect("creating twice is harmless");
    let list = e.devices();
    let route = device(&list.outputs, "Voxform Route");
    let mut cfg = EngineConfig { running: true, route: route.clone(), ..Default::default() };
    cfg.cleanup.low_cut = false;

    // 1. The tone reaches another process, unchanged without a voice.
    e.configure(cfg.clone());
    wait(&e, "mic and route", 3.0, |s| s.mic.state == UnitState::Live && s.route.state == UnitState::Live);
    std::thread::sleep(Duration::from_millis(300));
    let mut first = Recorder::start("voxform_mic");
    first.take(0.1); // Joining can begin with a moment of silence.
    let first = std::thread::spawn(move || first.take(2.5));
    std::thread::sleep(Duration::from_millis(500));
    record("voxform_mic", 1.0); // A second program must not disturb the first.
    let x = first.join().unwrap();
    assert!((level(&x, 440.0) - 0.25).abs() < 0.02, "level {}", level(&x, 440.0));
    assert!(longest_gap(&x) < 1.0, "gap of {} ms", longest_gap(&x));

    // 2. Verification hears its own signal, and only when the cable passes audio.
    let v = e.verify_route();
    assert!(v.ok, "{v:?}");
    pactl(&["set-sink-mute", "voxform_route", "1"]);
    let v = e.verify_route();
    assert!(!v.ok && v.message.contains("muted"), "{v:?}");
    pactl(&["set-sink-mute", "voxform_route", "0"]);

    // 3. Voices change the pitch; quick switching never interrupts the stream.
    let all = library::bundled();
    let by = |id: &str| all.iter().find(|p| p.id == id).unwrap();
    e.set_voice(Some(by("core.tiny")), 1.0);
    std::thread::sleep(Duration::from_millis(300));
    let x = record("voxform_mic", 1.0);
    assert!(level(&x, 440.0) < 0.05, "the original pitch is gone");
    let mut others = Recorder::start("voxform_mic");
    let gaps = e.meters().gaps;
    let recorder = std::thread::spawn(move || others.take(2.7));
    for i in 0..60 {
        e.set_voice(Some(&all[(i * 7) % 12]), 1.0);
        std::thread::sleep(Duration::from_millis(45));
    }
    let x = recorder.join().unwrap();
    assert!(longest_gap(&x) < 15.0, "gap of {} ms while switching", longest_gap(&x));
    assert_eq!(e.meters().gaps, gaps);

    // 4. Bypass is the plain microphone; mute is silence.
    cfg.bypass = true;
    e.configure(cfg.clone());
    std::thread::sleep(Duration::from_millis(200));
    assert!((level(&record("voxform_mic", 0.5), 440.0) - 0.25).abs() < 0.02);
    (cfg.bypass, cfg.muted) = (false, true);
    e.configure(cfg.clone());
    e.set_voice(None, 1.0);
    std::thread::sleep(Duration::from_millis(300));
    assert!(record("voxform_mic", 0.5).iter().all(|v| v.abs() < 1e-4));

    // 5. Sounds: "direct" is transmitted, "monitor" stays private. The monitor runs at 44.1 kHz.
    (cfg.muted, cfg.monitor, cfg.monitor_level, cfg.sound_level, cfg.trim_db) = (false, true, 1.0, 1.0, -24.0);
    e.configure(cfg.clone());
    wait(&e, "monitor", 3.0, |s| s.monitor.state == UnitState::Live);
    let clip: Vec<f32> = (0..96_000).map(|i| 0.3 * (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin()).collect();
    let clip = Arc::new(clip);
    for (route, heard_by_others) in [(SoundRoute::Direct, true), (SoundRoute::Monitor, false)] {
        let (mut me, mut others) = (Recorder::start("speakers.monitor"), Recorder::start("voxform_mic"));
        e.play(Play { id: 5, data: clip.clone(), start: 0, end: 96_000, gain: 1.0, route });
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(e.meters().playing, [5]);
        me.take(0.5);
        others.take(0.5);
        let (me, others) = (level(&me.take(0.5), 1000.0), level(&others.take(0.5), 1000.0));
        assert!(me > 0.25, "{route:?}: {me} in the headphones");
        assert_eq!(others > 0.25, heard_by_others, "{route:?}: {others} on the route");
        e.stop_all_sounds();
        std::thread::sleep(Duration::from_millis(150));
        assert!(e.meters().playing.is_empty());
    }
    cfg.trim_db = 0.0;

    // 6. Unplugging the microphone leaves the route open and silent; plugging it in resumes.
    //    A second microphone with another tone is the system default: the sound server likes to move
    //    streams of a lost device there, but nobody asked for that microphone to be heard.
    pactl(&["load-module", "module-null-sink", "sink_name=other"]);
    let mut laptop = load_mic("laptop", "Laptop Mic", "other");
    let _laptop_tone = Tone::new("other", 700.0);
    cfg.input = device(&e.devices().inputs, "Studio Mic");
    e.configure(cfg.clone());
    e.settle();
    pactl(&["set-default-source", "laptop"]);
    let mut others = Recorder::start("voxform_mic");
    let recorder = std::thread::spawn(move || others.take(4.0));
    std::thread::sleep(Duration::from_millis(500));
    pactl(&["unload-module", &mic_module]);
    wait(&e, "mic loss", 5.0, |s| s.mic.state == UnitState::Waiting && s.mic.reason == Some(Reason::NotFound));
    let x = recorder.join().unwrap();
    let foreign: Vec<_> = x.as_chunks::<2400>().0.iter().map(|c| level_in(c, 700.0)).collect();
    let ms = foreign.iter().filter(|v| **v > 0.02).count() * 50;
    assert!(ms == 0, "the other microphone was heard for {ms} ms: {foreign:.2?}");
    pactl(&["unload-module", &std::mem::take(&mut laptop)]);
    assert_eq!(e.status().route.state, UnitState::Live);
    assert!(record("voxform_mic", 0.4).iter().all(|v| v.abs() < 1e-3), "no other microphone may take over");
    mic_module = load_mic("usbmic", "Studio Mic", "feed");
    let t = wait(&e, "mic return", 6.0, |s| s.mic.state == UnitState::Live);
    println!("microphone back {t:.2} s after replugging");
    std::thread::sleep(Duration::from_millis(400));
    assert!(level(&record("voxform_mic", 0.5), 440.0) > 0.2);

    // 7. "System default" follows the system.
    let quiet = load_mic("quiet", "Quiet Mic", "other");
    cfg.input = None;
    e.configure(cfg.clone());
    pactl(&["set-default-source", "quiet"]);
    wait(&e, "new default", 5.0, |s| s.mic.device.as_deref() == Some("Quiet Mic") && s.mic.state == UnitState::Live);
    pactl(&["set-default-source", "voxform_mic"]);
    wait(&e, "loop refusal", 5.0, |s| s.mic.reason == Some(Reason::Loop));
    pactl(&["set-default-source", "usbmic"]);
    pactl(&["unload-module", &quiet]);
    wait(&e, "usual default", 6.0, |s| s.mic.device.as_deref() == Some("Studio Mic") && s.mic.state == UnitState::Live);

    // 8. Monitoring into the route is refused.
    cfg.monitor_device = route;
    e.configure(cfg.clone());
    wait(&e, "monitor refusal", 3.0, |s| s.monitor.reason == Some(Reason::Loop));
    cfg.monitor_device = None;
    e.configure(cfg.clone());

    // 9. Pulling out the headphones must not put the voice on the loudspeakers, where the microphone
    //    would pick it up again.
    let head = ["load-module", "module-null-sink", "sink_name=head", "sink_properties=\"device.description='Headphones'\""];
    let head = pactl(&head).trim().to_string();
    pactl(&["set-default-sink", "speakers"]);
    cfg.monitor_device = Some(DeviceRef { id: "pulseaudio:head".into(), name: "Headphones".into() });
    e.configure(cfg.clone());
    wait(&e, "headphones", 3.0, |s| s.monitor.device.as_deref() == Some("Headphones") && s.monitor.state == UnitState::Live);
    std::thread::sleep(Duration::from_millis(500));
    assert!(level(&record("head.monitor", 0.5), 440.0) > 0.15, "nothing in the headphones");
    let mut desk = Recorder::start("speakers.monitor");
    let desk = std::thread::spawn(move || desk.take(4.0));
    std::thread::sleep(Duration::from_millis(500));
    pactl(&["unload-module", &head]);
    wait(&e, "headphone loss", 5.0, |s| s.monitor.reason == Some(Reason::NotFound));
    let loud: Vec<_> = desk.join().unwrap().as_chunks::<2400>().0.iter().map(|c| level_in(c, 440.0)).collect();
    let ms = loud.iter().filter(|v| **v > 0.02).count() * 50;
    assert!(ms == 0, "the loudspeakers played the voice for {ms} ms: {loud:.2?}");
    cfg.monitor_device = None;
    e.configure(cfg.clone());

    // 10. The route disappears and comes back. Meanwhile the headphones keep working.
    managed::remove().unwrap();
    wait(&e, "route loss", 6.0, |s| s.route.state == UnitState::Waiting && s.monitor.state == UnitState::Live);
    std::thread::sleep(Duration::from_millis(500));
    assert!(level(&record("speakers.monitor", 0.5), 440.0) > 0.15, "monitor without route");
    managed::create().unwrap();
    let t = wait(&e, "route return", 6.0, |s| {
        s.route.state == UnitState::Live && s.mic.state == UnitState::Live && s.monitor.state == UnitState::Live
    });
    println!("route back {t:.2} s after it returned");
    std::thread::sleep(Duration::from_millis(500));
    assert!(level(&record("voxform_mic", 0.5), 440.0) > 0.2);

    // 11. Off means off: no device stays open.
    cfg.running = false;
    e.configure(cfg);
    e.settle();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(e.status().mic.state, UnitState::Off);
    let mine = |kind| {
        let (list, me) = (pactl(&["list", kind]), std::process::id());
        list.matches(&format!("cpal-pulseaudio-{me}")).count() + list.matches(&format!("voxform-{me}")).count()
    };
    assert_eq!((mine("source-outputs"), mine("sink-inputs")), (0, 0));
    drop(e);
    managed::remove().unwrap();
    let _ = mic_module;
}
