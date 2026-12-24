//! Commands that work on files and presets, without touching audio hardware.

use std::{error::Error, fs, path::Path, time::Instant};
use voxform_dsp::{
    library,
    preset::{Kind, Preset},
    stages::{self, Curve},
    Chain, Command, LiveGraph, Quality,
};

pub type Res<T = ()> = Result<T, Box<dyn Error>>;

pub fn load_preset(name: &str) -> Res<Preset> {
    if Path::new(name).exists() {
        return Preset::parse(&fs::read_to_string(name)?)
            .map_err(|e| e.iter().map(|i| format!("  {i}")).collect::<Vec<_>>().join("\n").into());
    }
    library::bundled()
        .into_iter()
        .find(|p| p.id == name || p.id.split('.').next_back() == Some(name))
        .ok_or_else(|| format!("no bundled preset or file called \"{name}\"").into())
}

pub fn read_wav(path: &str) -> Res<(Vec<f32>, u32)> {
    let mut r = hound::WavReader::open(path)?;
    let s = r.spec();
    let ch = s.channels.max(1) as usize;
    let raw: Vec<f32> = match s.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let k = 1.0 / (1i64 << (s.bits_per_sample - 1)) as f32;
            r.samples::<i32>().map(|v| v.map(|v| v as f32 * k)).collect::<Result<_, _>>()?
        }
    };
    Ok((raw.chunks(ch).map(|c| c.iter().sum::<f32>() / ch as f32).collect(), s.sample_rate))
}

pub fn write_wav(path: &str, data: &[f32], sr: u32) -> Res {
    let spec = hound::WavSpec { channels: 1, sample_rate: sr, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
    let mut w = hound::WavWriter::create(path, spec)?;
    for x in data {
        w.write_sample((x.clamp(-1.0, 1.0) * 32767.0) as i16)?;
    }
    Ok(w.finalize()?)
}

/// Runs audio through the complete live graph, compensating latency.
pub fn render(input: &[f32], sr: u32, voice: Option<&Preset>, space: Option<&Preset>, intensity: f32, q: Quality) -> Vec<f32> {
    let srf = sr as f32;
    let mut g = LiveGraph::new(srf);
    if let Some(p) = voice {
        g.apply(Command::Voice(Box::new(Chain::from_preset(p, intensity, srf, q))));
    }
    if let Some(p) = space {
        g.apply(Command::Space(Box::new(Chain::from_preset(p, 1.0, srf, q))));
    }
    // Let the switch finish before audio arrives.
    let lead = sr as usize / 4;
    let tail = sr as usize * if space.is_some() { 2 } else { 1 } / 2;
    let mut src = vec![0.0; lead];
    src.extend_from_slice(input);
    src.resize(src.len() + tail, 0.0);
    let mut out = vec![0.0; src.len()];
    let mut mon = vec![0.0; src.len()];
    for ((i, o), m) in src.chunks(480).zip(out.chunks_mut(480)).zip(mon.chunks_mut(480)) {
        g.process(i, o, m);
        while g.take_garbage().is_some() {}
    }
    let skip = lead + g.latency();
    out[skip..].to_vec()
}

pub fn cmd_render(args: &crate::Args) -> Res {
    let [input, output] = args.pos.as_slice() else {
        return Err(
            "usage: voxform render IN.wav OUT.wav [--voice ID] [--space ID] [--age N] [--intensity X] [--quality low|balanced|high]".into(),
        );
    };
    let (data, sr) = read_wav(input)?;
    let mut voice = args.get("voice").map(load_preset).transpose()?;
    if let Some(age) = args.get("age") {
        let t = library::bundled().into_iter().find(|p| p.kind == Kind::Timeline).ok_or("no timeline")?;
        voice = Some(t.at_age(age.parse()?));
    }
    let space = args.get("space").map(load_preset).transpose()?;
    let out = render(&data, sr, voice.as_ref(), space.as_ref(), args.num("intensity", 1.0)?, args.quality()?);
    write_wav(output, &out, sr)
}

/// Renders every bundled voice, soundspace and some Timeline positions into a folder.
pub fn cmd_render_all(args: &crate::Args) -> Res {
    let [input, dir] = args.pos.as_slice() else { return Err("usage: voxform render-all IN.wav OUTDIR".into()) };
    fs::create_dir_all(dir)?;
    let (data, sr) = read_wav(input)?;
    let q = args.quality()?;
    let lib = library::bundled();
    std::thread::scope(|s| {
        for p in &lib {
            let data = &data;
            s.spawn(move || {
                let list: Vec<(String, Preset)> = match p.kind {
                    Kind::Timeline => (1..=10).map(|d| (format!("age.{:03}", d * 10), p.at_age(d as f32 * 10.0))).collect(),
                    _ => vec![(p.id.clone(), p.clone())],
                };
                for (name, p) in list {
                    let out = match p.kind {
                        Kind::Soundspace => render(data, sr, None, Some(&p), 1.0, q),
                        _ => render(data, sr, Some(&p), None, 1.0, q),
                    };
                    if let Err(e) = write_wav(&format!("{dir}/{name}.wav"), &out, sr) {
                        eprintln!("{name}: {e}");
                    }
                }
            });
        }
    });
    Ok(())
}

/// RMS over active 50 ms frames with a 10 dB relative gate, after a simple presence weighting.
fn loudness(x: &[f32], sr: f32) -> f32 {
    use voxform_dsp::util::Biquad;
    let (mut hp, mut hs) = (Biquad::identity(), Biquad::identity());
    hp.highpass(sr, 60.0, 0.5);
    hs.high_shelf(sr, 1700.0, 4.0);
    let y: Vec<f32> = x.iter().map(|v| hs.tick(hp.tick(*v))).collect();
    let e: Vec<f32> = y.chunks((sr * 0.05) as usize).map(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).collect();
    let mean = |t: f32| {
        let v: Vec<f32> = e.iter().copied().filter(|x| *x > t).collect();
        v.iter().sum::<f32>() / v.len().max(1) as f32
    };
    let first = mean(1e-7);
    10.0 * mean(first * 0.1).max(1e-12).log10()
}

/// Measures how much louder or quieter each preset file is than the input and writes `gain_db`.
pub fn cmd_calibrate(args: &crate::Args) -> Res {
    let (inputs, files): (Vec<_>, Vec<_>) = args.pos.iter().partition(|p| p.ends_with(".wav"));
    if inputs.is_empty() || files.is_empty() {
        return Err("usage: voxform calibrate SPEECH.wav [MORE.wav] PRESET.json [...]".into());
    }
    let audio = inputs.iter().map(|p| read_wav(p)).collect::<Res<Vec<_>>>()?;
    for f in files {
        let mut p = Preset::parse(&fs::read_to_string(f)?).map_err(|e| format!("{f}: {}", e[0]))?;
        if p.kind == Kind::Timeline {
            continue;
        }
        let before = p.gain_db;
        p.gain_db = 0.0;
        let mut delta = 0.0;
        for (x, sr) in &audio {
            let out = match p.kind {
                Kind::Soundspace => render(x, *sr, None, Some(&p), 1.0, Quality::Balanced),
                _ => render(x, *sr, Some(&p), None, 1.0, Quality::Balanced),
            };
            delta += loudness(x, *sr as f32) - loudness(&out, *sr as f32);
        }
        p.gain_db = ((delta / audio.len() as f32).clamp(-24.0, 12.0) * 10.0).round() / 10.0;
        println!("{:<28} {:>6.1} dB (was {:.1})", p.id, p.gain_db, before);
        fs::write(f, p.to_json() + "\n")?;
    }
    Ok(())
}

/// Times each stage and preset on this machine.
pub fn cmd_bench(args: &crate::Args) -> Res {
    let sr = 48_000.0f32;
    let n = sr as usize * 4;
    // A buzzy vowel: worst case for the pitch engine, which only works hard on voiced sound.
    let mut ph = 0.0f32;
    let src: Vec<f32> = (0..n)
        .map(|i| {
            ph = (ph + (115.0 + 12.0 * (i as f32 / 9000.0).sin()) / sr).fract();
            (1.0 - 2.0 * ph).powi(3) * 0.3
        })
        .collect();
    let time = |c: &mut Chain| {
        let mut buf = src.clone();
        let t = Instant::now();
        for b in buf.chunks_mut(voxform_dsp::util::MAX_BLOCK) {
            c.process(b);
        }
        t.elapsed().as_secs_f32() / 4.0 * 100.0
    };
    println!("Share of one CPU core at 48 kHz, and delay added by processing\n");
    let mut rows = Vec::new();
    for s in stages::STAGES {
        let mut v = s.defaults();
        if s.id == "voice" {
            v[0] = 4.0;
        }
        let r = voxform_dsp::preset::Resolved { stage: s.id, values: v };
        let mut c = Chain::from_resolved(&[r], 0.0, sr, args.quality()?);
        rows.push((format!("stage {}", s.id), time(&mut c), c.latency()));
    }
    for p in library::bundled() {
        let p = if p.kind == Kind::Timeline { p.at_age(80.0) } else { p };
        let mut c = Chain::from_preset(&p, 1.0, sr, args.quality()?);
        rows.push((p.id.clone(), time(&mut c), c.latency()));
    }
    if args.get("json").is_some() {
        let list: Vec<_> = rows.iter().map(|r| serde_json::json!({"name": r.0, "cpu": r.1, "latency_ms": r.2 as f32 / 48.0})).collect();
        println!("{}", serde_json::to_string_pretty(&list)?);
    } else {
        for (n, t, l) in rows {
            println!("{n:<30} {t:>6.2} %  {:>6.1} ms", l as f32 / 48.0);
        }
    }
    Ok(())
}

pub fn cmd_lint(args: &crate::Args) -> Res {
    if args.pos.is_empty() {
        return Err("usage: voxform lint FILE.json [...]".into());
    }
    let mut failed = 0;
    let mut ids = std::collections::BTreeMap::new();
    for f in &args.pos {
        match Preset::parse(&fs::read_to_string(f)?) {
            Ok(p) => {
                if let Some(other) = ids.insert(p.id.clone(), f) {
                    failed += 1;
                    println!("✗ {f}\n    /id: \"{}\" is already used by {other}", p.id);
                    continue;
                }
                let sr = 48_000.0;
                let c = Chain::from_preset(&p, 1.0, sr, Quality::Balanced);
                println!("✓ {f}  {} {} ({} stages, {:.1} ms)", p.id, p.version, p.chain.len(), c.latency() as f32 / 48.0);
            }
            Err(issues) => {
                failed += 1;
                println!("✗ {f}");
                issues.iter().for_each(|i| println!("    {i}"));
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} of {} files have problems", args.pos.len()).into());
    }
    Ok(())
}

pub fn cmd_list() -> Res {
    for p in library::bundled() {
        println!("{:<11} {:<24} {:<16} {}", format!("{:?}", p.kind).to_lowercase(), p.id, p.name, p.description);
    }
    Ok(())
}

/// Emits the stage tables, or a JSON Schema built from them.
/// Undoes the widening of `f32` inside `json!`, so a limit of 0.3 is written as 0.3
/// and not as 0.30000001192092896, which would refuse a preset that says 0.3.
fn tidy(v: &mut serde_json::Value) {
    use serde_json::Value;
    match v {
        Value::Array(a) => a.iter_mut().for_each(tidy),
        Value::Object(o) => o.values_mut().for_each(tidy),
        Value::Number(n) if n.is_f64() => {
            let short = n.as_f64().map(|x| (x as f32).to_string()).and_then(|t| t.parse::<f64>().ok());
            if let Some(x) = short.and_then(serde_json::Number::from_f64) {
                *n = x;
            }
        }
        _ => {}
    }
}

pub fn cmd_spec(args: &crate::Args) -> Res {
    if args.get("schema").is_none() {
        let mut spec = serde_json::json!({
            "schema": voxform_dsp::preset::SCHEMA,
            "engine": voxform_dsp::preset::ENGINE_LEVEL,
            "max_stages": voxform_dsp::preset::MAX_STAGES,
            "stages": stages::STAGES,
        });
        tidy(&mut spec);
        println!("{}", serde_json::to_string_pretty(&spec)?);
        return Ok(());
    }
    use serde_json::{json, Map, Value};
    let stage_defs: Vec<Value> = stages::STAGES
        .iter()
        .map(|s| {
            let mut props = Map::new();
            for p in s.params {
                let unit = if p.unit.is_empty() { String::new() } else { format!(" ({})", p.unit) };
                let d = format!("{}{unit}. {}", p.label, p.help);
                props.insert(
                    p.id.into(),
                    match p.curve {
                        Curve::Choice(o) => json!({"enum": o, "default": o[p.default as usize], "description": d}),
                        _ => json!({"type": "number", "minimum": p.min, "maximum": p.max, "default": p.default, "description": d}),
                    },
                );
            }
            json!({
                "title": s.label, "description": s.summary, "type": "object",
                "required": ["stage"], "additionalProperties": false,
                "properties": {
                    "stage": {"const": s.id},
                    "enabled": {"type": "boolean", "default": true},
                    "params": {"type": "object", "additionalProperties": false, "properties": props}
                }
            })
        })
        .collect();
    let mut schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://raw.githubusercontent.com/V-Vendetta21/Voxform/main/packages/preset-schema/preset.schema.json",
        "title": "Voxform preset",
        "description": "Generated by `voxform spec --schema`. Do not edit by hand.",
        "type": "object",
        "required": ["schema", "kind", "id", "version", "name", "description", "category", "engine", "author", "license", "chain"],
        "additionalProperties": false,
        "properties": {
            "$schema": {"type": "string"},
            "schema": {"const": voxform_dsp::preset::SCHEMA},
            "kind": {"enum": ["voice", "soundspace", "timeline"]},
            "id": {"type": "string", "pattern": "^[a-z0-9-]+(\\.[a-z0-9-]+)+$", "maxLength": 80},
            "version": {"type": "string", "pattern": "^\\d{1,5}\\.\\d{1,5}\\.\\d{1,5}$"},
            "name": {"type": "string", "minLength": 1, "maxLength": 32},
            "description": {"type": "string", "maxLength": 200},
            "category": {"type": "string"},
            "tags": {"type": "array", "maxItems": 8, "items": {"type": "string", "minLength": 1, "maxLength": 24}},
            "engine": {"type": "integer", "minimum": 1, "maximum": voxform_dsp::preset::ENGINE_LEVEL},
            "author": {"type": "string", "minLength": 1, "maxLength": 80},
            "license": {"type": "string", "minLength": 1, "maxLength": 40},
            "attribution": {"type": "string"},
            "experimental": {"type": "boolean"},
            "gain_db": {"type": "number", "minimum": -24, "maximum": 12},
            "chain": {"type": "array", "maxItems": voxform_dsp::preset::MAX_STAGES, "items": {"oneOf": stage_defs}},
            "anchors": {"type": "array", "minItems": 2, "maxItems": 24, "items": {
                "type": "object", "required": ["age", "label", "params"], "additionalProperties": false,
                "properties": {
                    "age": {"type": "number", "minimum": 5, "maximum": 120},
                    "label": {"type": "string"},
                    "params": {"type": "object", "additionalProperties": {"type": "number"}}
                }
            }}
        }
    });
    tidy(&mut schema);
    println!("{}", serde_json::to_string_pretty(&schema)?);
    Ok(())
}
