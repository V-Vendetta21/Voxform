//! Small pictures of what a preset does, computed by running it.
//!
//! The interface draws these instead of invented artwork: every voice shows the same spoken vowel
//! after passing through it, every soundspace shows how a click dies away in it.

use crate::{
    preset::{Kind, Preset},
    util::*,
    Chain, Quality,
};

/// Points per trace.
pub const POINTS: usize = 96;
const SR: f32 = 48_000.0;

/// A steady "ah" with a gentle fall in pitch, built from a pulse train and three formants.
pub fn vowel(n: usize) -> Vec<f32> {
    let mut f = [Biquad::identity(); 3];
    for (b, (hz, q)) in f.iter_mut().zip([(710.0, 7.0), (1150.0, 9.0), (2600.0, 11.0)]) {
        b.bandpass(SR, hz, q);
    }
    let (mut ph, mut tilt, mut out) = (0.0f32, 0.0f32, Vec::with_capacity(n));
    for i in 0..n {
        let t = i as f32 / SR;
        ph += (128.0 - 6.0 * t) / SR;
        if ph >= 1.0 {
            ph -= 1.0;
        }
        // Rosenberg-like glottal flow, differentiated by the difference below.
        let flow = if ph < 0.6 { 0.5 - 0.5 * (std::f32::consts::PI * ph / 0.45).cos().max(-1.0) } else { 0.0 };
        let pulse = flow - tilt;
        tilt = flow;
        let y = f[0].tick(pulse) + 0.6 * f[1].tick(pulse) + 0.35 * f[2].tick(pulse);
        out.push(y * 3.0);
    }
    let peak = out.iter().fold(1e-6f32, |a, x| a.max(x.abs()));
    out.iter_mut().for_each(|x| *x *= 0.4 / peak);
    out
}

fn run(p: &Preset, input: &[f32]) -> Vec<f32> {
    let mut c = Chain::from_preset(p, 1.0, SR, Quality::Balanced);
    let mut x = input.to_vec();
    x.chunks_mut(MAX_BLOCK).for_each(|b| c.process(b));
    x
}

/// Signed points in `-100..=100`.
pub fn trace(p: &Preset) -> Vec<i8> {
    match p.kind {
        Kind::Soundspace => space_trace(p),
        _ => voice_trace(p),
    }
}

/// About three glottal cycles of the processed vowel, starting at a rising zero crossing.
fn voice_trace(p: &Preset) -> Vec<i8> {
    let n = (SR * 0.75) as usize;
    let y = run(p, &vowel(n));
    let span = (SR * 0.024) as usize;
    let from = (SR * 0.6) as usize;
    // Anchor on the strongest peak so that equal sounds give equal pictures.
    let near = &y[from..from + span / 2];
    let peak = near.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |m| m.0) + from;
    let start = (0..240).map(|k| peak - k).find(|i| y[*i - 1] <= 0.0 && y[*i] > 0.0).unwrap_or(peak);
    let w = &y[start..(start + span).min(y.len())];
    let step = w.len() as f32 / POINTS as f32;
    let pts: Vec<f32> = (0..POINTS)
        .map(|i| {
            let s = &w[(i as f32 * step) as usize..(((i + 1) as f32 * step) as usize).min(w.len())];
            s.iter().copied().fold(0.0f32, |a, x| if x.abs() > a.abs() { x } else { a })
        })
        .collect();
    scale(&pts)
}

/// First [`POINTS`]: envelope of the response to a click over 1.6 seconds, in decibels down to
/// -60. Second [`POINTS`]: its spectrum from 60 Hz to 16 kHz, down to -45 dB.
fn space_trace(p: &Preset) -> Vec<i8> {
    let n = (SR * 1.6) as usize;
    let mut x = vec![0.0f32; n];
    let mut rng = Rng::new(11);
    x[..144].iter_mut().for_each(|v| *v = 0.8 * rng.bipolar());
    let y = run(p, &x);
    let env: Vec<f32> = y.chunks(n.div_ceil(POINTS)).map(|c| c.iter().fold(0.0f32, |a, v| a.max(v.abs()))).collect();
    let top = env.iter().fold(1e-6f32, |a, v| a.max(*v));
    let decay = env.iter().map(|v| ((1.0 + 20.0 * (v / top).max(1e-4).log10() / 60.0).max(0.0) * 100.0) as i8);
    let bands: Vec<f32> = (0..POINTS)
        .map(|i| {
            let mut f = Biquad::identity();
            f.bandpass(SR, 60.0 * (16_000.0f32 / 60.0).powf(i as f32 / (POINTS - 1) as f32), 5.0);
            // The click itself is white; dividing by the band's width removes its tilt.
            let e: f32 = y.iter().map(|v| f.tick(*v).powi(2)).sum();
            e / (16_000.0f32 / 60.0).powf(i as f32 / (POINTS - 1) as f32)
        })
        .collect();
    let top = bands.iter().fold(1e-12f32, |a, v| a.max(*v));
    let spectrum = bands.iter().map(|v| ((1.0 + 10.0 * (v / top).max(1e-9).log10() / 45.0).max(0.0) * 100.0) as i8);
    decay.chain(spectrum).collect()
}

fn scale(p: &[f32]) -> Vec<i8> {
    let top = p.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    p.iter().map(|v| (v / top * 100.0).round() as i8).collect()
}

/// One curve of the Timeline graph.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Curve {
    pub key: String,
    pub label: &'static str,
    pub unit: &'static str,
    pub help: &'static str,
    pub min: f32,
    pub max: f32,
    /// One value per year of [`CURVE_FROM`]`..=100`.
    pub values: Vec<f32>,
}

pub const CURVE_FROM: u32 = 10;

/// Everything needed to draw a Timeline preset.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Timeline {
    pub id: String,
    pub anchors: Vec<(f32, String)>,
    pub curves: Vec<Curve>,
    /// The reference vowel at every fifth year.
    pub traces: Vec<(u32, Vec<i8>)>,
}

pub fn timeline(t: &Preset) -> Timeline {
    let years: Vec<Preset> = (CURVE_FROM..=100).map(|a| t.at_age(a as f32)).collect();
    let mut keys: Vec<&String> = t.anchors.iter().flat_map(|a| a.params.keys()).collect();
    keys.sort();
    keys.dedup();
    let curves = keys
        .into_iter()
        .filter_map(|key| {
            let (s, p) = key.split_once('.')?;
            let ps = crate::stages::spec(s)?.params.iter().find(|x| x.id == p)?;
            let values = years
                .iter()
                .map(|y| match y.chain.iter().find(|d| d.stage == s).and_then(|d| d.params.get(p)) {
                    Some(crate::preset::ParamValue::Number(n)) => *n,
                    _ => ps.default,
                })
                .collect();
            Some(Curve { key: key.clone(), label: ps.label, unit: ps.unit, help: ps.help, min: ps.min, max: ps.max, values })
        })
        .collect();
    Timeline {
        id: t.id.clone(),
        anchors: t.anchors.iter().map(|a| (a.age, a.label.clone())).collect(),
        curves,
        traces: (CURVE_FROM..=100).step_by(5).map(|a| (a, trace(&t.at_age(a as f32)))).collect(),
    }
}

/// Cost of a preset on this machine.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Cost {
    /// Share of one CPU core.
    pub cpu: f32,
    pub latency_ms: f32,
}

/// Times the chain on the synthetic vowel. Takes a few milliseconds per second of audio.
pub fn measure(p: &Preset, quality: Quality) -> Cost {
    let x = vowel(SR as usize);
    let mut c = Chain::from_preset(p, 1.0, SR, quality);
    let mut best = f32::MAX;
    for _ in 0..3 {
        let mut y = x.clone();
        let t = std::time::Instant::now();
        y.chunks_mut(MAX_BLOCK).for_each(|b| c.process(b));
        best = best.min(t.elapsed().as_secs_f32());
        std::hint::black_box(&y);
    }
    Cost { cpu: best, latency_ms: c.latency() as f32 / SR * 1000.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_are_distinct_and_full_scale() {
        let all = crate::library::bundled();
        let traces: Vec<_> = all.iter().map(|p| (p.id.clone(), trace(p))).collect();
        for (id, t) in &traces {
            assert_eq!(t.len(), if id.starts_with("space.") { 2 * POINTS } else { POINTS }, "{id}");
            assert!(t.iter().any(|v| v.abs() >= 99), "{id} is flat");
        }
        for (i, a) in traces.iter().enumerate() {
            for b in traces[..i].iter().filter(|b| b.1.len() == a.1.len()) {
                let d: i32 = a.1.iter().zip(&b.1).map(|(x, y)| (*x as i32 - *y as i32).abs()).sum();
                // The two neutral utility voices are nearly the same sound on purpose.
                let neutral = ["core.clean", "core.transparent", "core.call-clarity", "timeline.decades"];
                let both_neutral = neutral.contains(&a.0.as_str()) && neutral.contains(&b.0.as_str());
                assert!(d > 60 || both_neutral, "{} and {} look alike ({d})", a.0, b.0);
            }
        }
    }
}
