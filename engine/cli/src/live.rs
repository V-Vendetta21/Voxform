//! Commands that touch audio devices.

use crate::{
    offline::{self, Res},
    Args,
};
use std::{
    io::BufRead,
    sync::mpsc,
    time::{Duration, Instant},
};
use voxform_audio::{
    platform::{self, managed},
    sounds, DeviceInfo, DeviceRef, Engine, EngineConfig, LatencyMode, Status, Unit, UnitState,
};
use voxform_dsp::{Play, SoundRoute};

pub fn cmd_devices() -> Res<()> {
    let list = Engine::new().devices();
    println!("Inputs");
    for d in &list.inputs {
        println!("  {} {}{}", if d.is_default { "*" } else { " " }, d.name, if d.loopback { "  (loopback, not a microphone)" } else { "" });
    }
    println!("Outputs");
    for d in &list.outputs {
        let route = d.virtual_route.map_or(String::new(), |p| {
            format!("  ({p} route; other applications select \"{}\")", d.capture.as_deref().unwrap_or("missing recording side"))
        });
        println!("  {} {}{route}", if d.is_default { "*" } else { " " }, d.name);
    }
    if !list.outputs.iter().any(|d| d.virtual_route.is_some()) {
        println!("\nNo virtual route found. {}", advice());
    }
    Ok(())
}

fn advice() -> String {
    let info = platform::info();
    if info.can_manage {
        return "Create one with: voxform route create".into();
    }
    match info.providers.first() {
        Some(p) => format!("Install a virtual cable such as {} ({}).", p.name, p.url),
        None => "Start PulseAudio or PipeWire first.".into(),
    }
}

fn pick(list: &[DeviceInfo], want: &str) -> Res<DeviceRef> {
    let w = want.to_lowercase();
    let hits: Vec<_> = list.iter().filter(|d| d.id == want || d.name.to_lowercase().contains(&w)).collect();
    match hits.as_slice() {
        [d] => Ok(DeviceRef { id: d.id.clone(), name: d.name.clone() }),
        [] => Err(format!("no device matches \"{want}\"").into()),
        many => match many.iter().find(|d| d.id == want || d.name.to_lowercase() == w) {
            Some(d) => Ok(DeviceRef { id: d.id.clone(), name: d.name.clone() }),
            None => {
                Err(format!("\"{want}\" matches several devices: {}", many.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", "))
                    .into())
            }
        },
    }
}

fn config(args: &Args, e: &Engine) -> Res<EngineConfig> {
    let list = e.devices();
    let route = match args.get("route") {
        Some("none") => None,
        Some(r) => Some(pick(&list.outputs, r)?),
        None => list
            .outputs
            .iter()
            .filter(|d| d.virtual_route.is_some() && d.capture.is_some())
            .max_by_key(|d| d.managed)
            .map(|d| DeviceRef { id: d.id.clone(), name: d.name.clone() }),
    };
    Ok(EngineConfig {
        running: true,
        input: args.get("input").map(|i| pick(&list.inputs, i)).transpose()?,
        route,
        monitor: args.get("monitor").is_some(),
        latency: match args.get("latency") {
            None | Some("balanced") => LatencyMode::Balanced,
            Some("low") => LatencyMode::Low,
            Some("safe") => LatencyMode::Safe,
            Some(o) => return Err(format!("unknown latency mode \"{o}\"").into()),
        },
        ..Default::default()
    })
}

pub fn cmd_route(args: &Args) -> Res<()> {
    match args.pos.first().map(|s| s.as_str()) {
        Some("create") => {
            managed::create()?;
            println!("Created. Select \"{}\" as the microphone in other applications.", platform::MANAGED_SOURCE_LABEL);
        }
        Some("remove") => {
            managed::remove()?;
            println!("Removed.");
        }
        Some("verify") => {
            let e = Engine::new();
            let cfg = config(args, &e)?;
            if cfg.route.is_none() {
                return Err(format!("no virtual route found. {}", advice()).into());
            }
            e.configure(cfg);
            e.settle();
            let v = e.verify_route();
            println!("{}", v.message);
            if let Some(c) = v.capture {
                println!("Listened to \"{c}\": {:.0} dB with the test signal, {:.0} dB without.", v.heard_db, v.before_db);
            }
            if !v.ok {
                return Err("route not verified".into());
            }
        }
        _ => return Err("usage: voxform route create|remove|verify".into()),
    }
    Ok(())
}

fn unit(name: &str, u: &Unit) -> String {
    let dev = u.device.as_deref().unwrap_or("system default");
    match u.state {
        UnitState::Off => format!("{name}: off"),
        UnitState::Live => format!("{name}: {dev} at {} Hz", u.rate.unwrap_or(0)),
        UnitState::Waiting => {
            format!("{name}: waiting for {dev} ({:?}{})", u.reason, u.detail.as_ref().map_or(String::new(), |d| format!(", {d}")))
        }
    }
}

fn describe(s: &Status) -> String {
    [unit("microphone", &s.mic), unit("route", &s.route), unit("monitor", &s.monitor)].join("\n")
        + if s.fault { "\nvoice stopped after a fault; dry signal is playing" } else { "" }
}

/// One line of the interactive console. Returns false to quit.
fn console(e: &Engine, cfg: &mut EngineConfig, line: &str) -> Res<bool> {
    let mut w = line.split_whitespace();
    let (cmd, arg) = (w.next().unwrap_or(""), w.next().unwrap_or(""));
    let on = arg != "off";
    match cmd {
        "" => {}
        "voice" if arg == "none" => e.set_voice(None, 1.0),
        "voice" => e.set_voice(Some(&offline::load_preset(arg)?), 1.0),
        "age" => e.set_voice(Some(&offline::load_preset("timeline.decades")?.at_age(arg.parse().map_err(|_| "age needs a number")?)), 1.0),
        "space" if arg == "none" => e.set_space(None, 1.0),
        "space" => e.set_space(Some(&offline::load_preset(arg)?), 1.0),
        "bypass" => cfg.bypass = on,
        "mute" => cfg.muted = on,
        "monitor" => cfg.monitor = on,
        "denoise" => cfg.cleanup.denoise = if on { 1.0 } else { 0.0 },
        "play" => {
            let clip = sounds::load(std::path::Path::new(line.trim_start()[4..].trim()))?;
            e.play(Play { id: 1, start: 0, end: clip.data.len(), data: clip.data, gain: 1.0, route: SoundRoute::Direct });
        }
        "stop" => e.stop_all_sounds(),
        "verify" => println!("{}", e.verify_route().message),
        "status" => {
            let m = e.meters();
            println!(
                "{}\ndelay {:.1} ms (capture {:.1}, buffer {:.1}, processing {:.1}, playback {:.1}), load {:.1} %, interruptions {}, in {:.3}, out {:.3}",
                describe(&e.status()), m.latency.total, m.latency.capture, m.latency.buffer, m.latency.processing, m.latency.playback, m.load * 100.0, m.gaps, m.mic, m.out
            );
        }
        "quit" | "exit" => return Ok(false),
        _ => println!("voice ID|none, age N, space ID|none, bypass|mute|monitor|denoise on|off, play FILE, stop, status, verify, quit"),
    }
    e.configure(cfg.clone());
    Ok(true)
}

pub fn cmd_run(args: &Args) -> Res<()> {
    let e = Engine::new();
    let mut cfg = config(args, &e)?;
    if let Some(v) = args.get("voice") {
        e.set_voice(Some(&offline::load_preset(v)?), args.num("intensity", 1.0)?);
    }
    if args.get("age").is_some() {
        e.set_voice(Some(&offline::load_preset("timeline.decades")?.at_age(args.num("age", 30.0)?)), 1.0);
    }
    if let Some(s) = args.get("space") {
        e.set_space(Some(&offline::load_preset(s)?), 1.0);
    }
    if cfg.route.is_none() && !cfg.monitor {
        println!("No virtual route found, so nothing will be audible. {}", advice());
    }
    e.configure(cfg.clone());
    e.settle();
    let mut last = e.status();
    println!("{}\nType \"help\" for commands, \"quit\" to stop.", describe(&last));

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let end =
        args.get("seconds").map(|_| args.num("seconds", 0.0)).transpose()?.map(|s| Instant::now() + Duration::from_secs_f32(s.max(0.0)));
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(l) => match console(&e, &mut cfg, &l) {
                Ok(true) => {}
                Ok(false) => return Ok(()),
                Err(x) => println!("{x}"),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            // Input closed, for example under a service manager: keep running until the time is up.
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(200)),
        }
        let s = e.status();
        if s != last {
            println!("{}", describe(&s));
            last = s;
        }
        if end.is_some_and(|t| Instant::now() >= t) {
            return Ok(());
        }
    }
}
