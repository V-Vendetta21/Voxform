//! Behaviour of the assembled graph: transparency, latency, switching, routing of sounds.

mod common;
use common::*;
use std::sync::Arc;
use voxform_dsp::{
    library,
    preset::{Kind, Preset},
    Chain, Cleanup, Command, LiveGraph, Play, Quality, SoundRoute,
};

fn preset(id: &str) -> Preset {
    library::bundled().into_iter().find(|p| p.id == id).unwrap()
}
fn chain(p: &Preset) -> Box<Chain> {
    Box::new(Chain::from_preset(p, 1.0, SR, Quality::Balanced))
}
fn run(g: &mut LiveGraph, x: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut r, mut m) = (vec![0.0; x.len()], vec![0.0; x.len()]);
    for ((i, r), m) in x.chunks(256).zip(r.chunks_mut(256)).zip(m.chunks_mut(256)) {
        g.process(i, r, m);
        while g.take_garbage().is_some() {}
    }
    (r, m)
}
fn flat() -> Cleanup {
    Cleanup { low_cut: false, ..Default::default() }
}
/// Lag with the highest correlation.
fn lag(a: &[f32], b: &[f32], max: usize) -> usize {
    let n = a.len() - max;
    (0..max)
        .max_by(|&x, &y| {
            let c = |l: usize| a[..n].iter().zip(&b[l..]).map(|(p, q)| p * q).sum::<f32>();
            c(x).total_cmp(&c(y))
        })
        .unwrap()
}

#[test]
fn transparent_voice_is_transparent() {
    let mut g = LiveGraph::new(SR);
    g.apply(Command::Cleanup(flat()));
    g.apply(Command::Voice(chain(&preset("core.transparent"))));
    let x = speech(140.0, 1.5, SR);
    run(&mut g, &x);
    let (y, _) = run(&mut g, &x);
    let d = g.latency();
    let err = (d..x.len()).map(|i| (y[i] - x[i - d]).abs()).fold(0.0, f32::max);
    assert!(err < 2e-4, "differs by {err}");
}

#[test]
fn bypass_is_dry_and_nearly_immediate() {
    let mut g = LiveGraph::new(SR);
    g.apply(Command::Voice(chain(&preset("core.tiny"))));
    let x = speech(120.0, 1.0, SR);
    run(&mut g, &x);
    g.apply(Command::Bypass(true));
    let (y, _) = run(&mut g, &x);
    let d = g.latency();
    assert!(d < 100, "bypass must not carry the voice engine's delay, has {d}");
    let settled = (0.045 * SR) as usize;
    let err = (settled..x.len()).map(|i| (y[i] - x[i - d]).abs()).fold(0.0, f32::max);
    assert!(err < 1e-3, "still {err} away from dry 45 ms after bypass");
}

#[test]
fn reported_latency_matches_reality() {
    for id in ["core.clean", "core.gravel", "core.ember", "timeline.decades"] {
        let p = preset(id);
        let p = if p.kind == Kind::Timeline { p.at_age(30.0) } else { p };
        // Remove pitch-moving parameters so that the output still correlates with the input.
        let mut p = p.clone();
        for s in &mut p.chain {
            if ["voice", "tremolo", "breath"].contains(&s.stage.as_str()) {
                s.params.clear();
            }
            if s.stage == "tremolo" || s.stage == "breath" || s.stage == "drive" || s.stage == "eq" {
                s.params.insert(
                    if s.stage == "tremolo" {
                        "depth"
                    } else if s.stage == "eq" {
                        "low_db"
                    } else if s.stage == "drive" {
                        "mix"
                    } else {
                        "amount"
                    }
                    .into(),
                    voxform_dsp::preset::ParamValue::Number(0.0),
                );
            }
        }
        let mut g = LiveGraph::new(SR);
        g.apply(Command::Cleanup(flat()));
        g.apply(Command::Voice(chain(&p)));
        let x = speech(140.0, 1.0, SR);
        run(&mut g, &x);
        let (y, _) = run(&mut g, &x);
        let (want, got) = (g.latency(), lag(&x, &y, 2000));
        assert!(want.abs_diff(got) <= 12, "{id}: reports {want}, measured {got}");
    }
}

#[test]
fn added_latency_meets_the_target() {
    for p in library::bundled() {
        let p = if p.kind == Kind::Timeline { p.at_age(100.0) } else { p };
        for (q, max) in [(Quality::Low, 16.0), (Quality::Balanced, 20.0), (Quality::High, 24.0)] {
            let mut g = LiveGraph::new(SR);
            let c = Box::new(Chain::from_preset(&p, 1.0, SR, q));
            g.apply(Command::Voice(c));
            let ms = g.latency() as f32 / 48.0;
            assert!(ms < max, "{} adds {ms} ms in {q:?}", p.id);
        }
    }
}

#[test]
fn switching_voices_does_not_click() {
    // A click is a jump in the waveform that neither voice produces on its own. Compare the
    // largest second difference during rapid switching with the largest one during steady use.
    let x = speech(125.0, 1.2, SR);
    let rough = |y: &[f32]| y.windows(3).map(|w| (w[2] - 2.0 * w[1] + w[0]).abs()).fold(0.0, f32::max);
    let ids = ["core.deep", "core.tiny", "core.giant", "core.clean", "core.soft", "core.transparent"];
    let mut steady = 0.0f32;
    for id in ids {
        let mut g = LiveGraph::new(SR);
        g.apply(Command::Voice(chain(&preset(id))));
        run(&mut g, &x);
        steady = steady.max(rough(&run(&mut g, &x).0));
    }
    let mut g = LiveGraph::new(SR);
    run(&mut g, &x);
    let mut worst = 0.0f32;
    for (k, seg) in x.chunks(3000).chain(x.chunks(2100)).enumerate() {
        g.apply(Command::Voice(chain(&preset(ids[k % ids.len()]))));
        worst = worst.max(rough(&run(&mut g, seg).0));
    }
    assert!(worst < steady * 1.25, "switching roughness {worst} against {steady} in steady use");
}

#[test]
fn timeline_sweep_is_smooth_and_level() {
    let t = preset("timeline.decades");
    let base = t.at_age(30.0);
    let mut g = LiveGraph::new(SR);
    g.apply(Command::Voice(chain(&base)));
    let x = speech(130.0, 4.0, SR);
    run(&mut g, &x[..24_000]);
    let mut out = Vec::new();
    let steps = x.len() / 480;
    for (k, seg) in x.chunks(480).enumerate() {
        let age = 10.0 + 90.0 * k as f32 / steps as f32;
        for (si, r) in t.at_age(age).resolve(1.0).iter().enumerate() {
            for (pi, v) in r.values.iter().enumerate() {
                g.apply(Command::VoiceParam { stage: si as u8, param: pi as u8, value: *v });
            }
        }
        out.extend(run(&mut g, seg).0);
    }
    let level: Vec<f32> = out.chunks(24_000).map(|c| 20.0 * rms(c).max(1e-6).log10()).collect();
    let (lo, hi) = level.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
    assert!(hi - lo < 9.0, "level wanders {} dB over the sweep", hi - lo);
}

#[test]
fn sounds_go_where_they_are_sent() {
    let clip = Arc::new((0..9600).map(|i| (i as f32 * 0.05).sin() * 0.4).collect::<Vec<_>>());
    let play = |route| Command::Play(Box::new(Play { id: 7, data: clip.clone(), start: 0, end: usize::MAX, gain: 1.0, route }));
    let quiet = vec![0.0; 9600];
    for (route, on_route) in [(SoundRoute::Direct, true), (SoundRoute::Voice, true), (SoundRoute::Monitor, false)] {
        let mut g = LiveGraph::new(SR);
        g.apply(Command::Monitor(1.0));
        run(&mut g, &quiet);
        g.apply(play(route));
        assert_eq!(g.playing().iter().filter(|i| **i == 7).count(), 1);
        let (r, m) = run(&mut g, &quiet);
        assert_eq!(rms(&r) > 0.05, on_route, "{route:?} on route");
        assert!(rms(&m) > 0.05, "{route:?} must be audible to the user");
        assert!(g.playing().iter().all(|i| *i == 0), "finished clip still listed");
    }
    // Stop-all fades out within a few milliseconds.
    let mut g = LiveGraph::new(SR);
    g.apply(play(SoundRoute::Direct));
    run(&mut g, &quiet[..2000]);
    g.apply(Command::StopAllSounds);
    run(&mut g, &quiet[..480]);
    assert!(rms(&run(&mut g, &quiet[..2000]).0) < 1e-5);
}

#[test]
fn mute_silences_the_route_but_not_the_monitor() {
    let mut g = LiveGraph::new(SR);
    g.apply(Command::Monitor(1.0));
    g.apply(Command::Mute(true));
    let x = speech(120.0, 1.0, SR);
    run(&mut g, &x);
    let (r, m) = run(&mut g, &x);
    assert!(rms(&r) < 1e-6 && rms(&m) > 0.01);
}

#[test]
fn monitor_is_off_by_default() {
    let mut g = LiveGraph::new(SR);
    let (_, m) = run(&mut g, &speech(120.0, 0.5, SR));
    assert_eq!(rms(&m), 0.0);
}

#[cfg(feature = "denoise")]
#[test]
fn noise_suppression_lowers_noise_between_words() {
    let mut rng = voxform_dsp::util::Rng::new(3);
    let noise: Vec<f32> = (0..96_000).map(|_| rng.bipolar() * 0.03).collect();
    let mut g = LiveGraph::new(SR);
    run(&mut g, &noise);
    let before = rms(&run(&mut g, &noise).0);
    g.apply(Command::Cleanup(Cleanup { denoise: 1.0, ..Default::default() }));
    run(&mut g, &noise);
    let after = rms(&run(&mut g, &noise).0);
    assert!(after < before * 0.35, "{before} -> {after}");
}
