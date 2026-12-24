//! Nothing a valid preset can do may produce NaN, runaway output or clipping past the ceiling.

mod common;
use common::*;
use voxform_dsp::{
    library,
    preset::{Kind, Resolved},
    stages::{self, STAGES},
    util::{Rng, MAX_BLOCK},
    Chain, Command, LiveGraph, Quality,
};

fn signals(sr: f32) -> Vec<(&'static str, Vec<f32>)> {
    let n = (sr * 0.4) as usize;
    let mut rng = Rng::new(5);
    vec![
        ("speech", speech(130.0, 0.6, sr)),
        ("noise", (0..n).map(|_| rng.bipolar()).collect()),
        ("silence", vec![0.0; n]),
        ("dc", vec![1.0; n]),
        ("impulse", (0..n).map(|i| if i == 100 { 1.0 } else { 0.0 }).collect()),
        ("square", (0..n).map(|i| if (i / 200) % 2 == 0 { 1.0 } else { -1.0 }).collect()),
    ]
}

#[test]
fn every_stage_survives_extreme_valid_values() {
    let mut rng = Rng::new(42);
    let sigs = signals(SR);
    for s in STAGES {
        let mut cases = vec![s.defaults()];
        cases.push(s.params.iter().map(|p| p.min).collect());
        cases.push(s.params.iter().map(|p| p.max).collect());
        for i in 0..s.params.len() {
            for v in [s.params[i].min, s.params[i].max] {
                let mut c = s.defaults();
                c[i] = v;
                cases.push(c);
            }
        }
        for _ in 0..12 {
            cases.push(
                s.params
                    .iter()
                    .map(|p| {
                        if rng.unit() < 0.4 {
                            if rng.unit() < 0.5 {
                                p.min
                            } else {
                                p.max
                            }
                        } else {
                            p.min + (p.max - p.min) * rng.unit()
                        }
                    })
                    .collect(),
            );
        }
        for values in cases {
            for q in [Quality::Low, Quality::High] {
                let mut st = stages::build(s.id, SR, q, &values).unwrap();
                for (name, sig) in &sigs {
                    let mut buf = sig.clone();
                    let mut peak = 0.0f32;
                    for b in buf.chunks_mut(MAX_BLOCK) {
                        st.process(b);
                        for x in b.iter() {
                            assert!(x.is_finite(), "{} produced a non-finite value on {name} with {values:?}", s.id);
                            peak = peak.max(x.abs());
                        }
                    }
                    // 60 dB above full scale would mean instability rather than gain.
                    assert!(peak < 1000.0, "{} reached {peak} on {name} with {values:?}", s.id);
                }
            }
        }
    }
}

#[test]
fn every_preset_stays_under_the_ceiling_at_every_rate_and_block_size() {
    let ceiling = 0.8913;
    for (sr, block) in [(48_000.0f32, 480usize), (44_100.0, 441), (96_000.0, 64), (48_000.0, 37), (16_000.0, 160)] {
        let src: Vec<f32> = speech(110.0, 0.9, sr).iter().map(|x| x * 3.0).collect();
        for p in library::bundled() {
            let p = if p.kind == Kind::Timeline { p.at_age(100.0) } else { p };
            let mut g = LiveGraph::new(sr);
            let c = Box::new(Chain::from_preset(&p, 1.5, sr, Quality::Balanced));
            g.apply(if p.kind == Kind::Soundspace { Command::Space(c) } else { Command::Voice(c) });
            let (mut r, mut m) = (vec![0.0; block], vec![0.0; block]);
            for i in src.chunks(block) {
                let n = i.len();
                g.process(i, &mut r[..n], &mut m[..n]);
                for x in &r[..n] {
                    assert!(x.is_finite() && x.abs() <= ceiling, "{} at {sr}/{block}: {x}", p.id);
                }
            }
            assert!(!g.take_meters().fault, "{} tripped the fault guard", p.id);
        }
    }
}

#[test]
fn a_misbehaving_input_never_reaches_the_route() {
    let mut g = LiveGraph::new(SR);
    let input = [f32::NAN, f32::INFINITY, -f32::INFINITY, 1e30, 0.5, -1e30, 0.0, 0.1].repeat(64);
    let (mut r, mut m) = (vec![0.0; input.len()], vec![0.0; input.len()]);
    g.process(&input, &mut r, &mut m);
    assert!(r.iter().chain(&m).all(|x| x.is_finite() && x.abs() < 0.9));
}

#[test]
fn a_fault_falls_back_to_the_dry_voice() {
    let mut g = LiveGraph::new(SR);
    let p = library::bundled().into_iter().find(|p| p.id == "core.abyss").unwrap();
    g.apply(Command::Voice(Box::new(Chain::from_preset(&p, 1.0, SR, Quality::Balanced))));
    let src = speech(120.0, 1.0, SR);
    let (mut r, mut m) = (vec![0.0; src.len()], vec![0.0; src.len()]);
    g.process(&src, &mut r, &mut m);
    g.trip();
    g.process(&src, &mut r, &mut m);
    let d = 72; // limiter look-ahead
    let err: f32 = (d..src.len()).map(|i| (r[i] - src[i - d]).abs()).fold(0.0, f32::max);
    assert!(err < 1e-3, "dry signal differs by {err}");
    assert!(g.take_meters().fault);
    let _ = Resolved { stage: "eq", values: vec![] };
}
