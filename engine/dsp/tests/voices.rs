//! The library itself: pitch and formant accuracy, distinctness, loudness, data quality.

mod common;
use common::*;
use std::collections::BTreeSet;
use voxform_dsp::{
    library,
    preset::{Kind, Preset, Resolved},
    stages, Chain, Quality,
};

fn render(c: &mut Chain, x: &[f32]) -> Vec<f32> {
    let mut y = x.to_vec();
    y.extend(vec![0.0; 12_000]);
    y.chunks_mut(32).for_each(|b| c.process(b));
    y[c.latency()..].to_vec()
}
fn voice(pairs: &[(&str, f32)], q: Quality) -> Chain {
    let s = stages::spec("voice").unwrap();
    let mut v = s.defaults();
    for (k, x) in pairs {
        v[s.index(k).unwrap()] = *x;
    }
    Chain::from_resolved(&[Resolved { stage: "voice", values: v }], 0.0, SR, q)
}

#[test]
fn pitch_lands_where_asked_for_low_mid_and_high_speakers() {
    for f0 in [95.0, 140.0, 220.0, 300.0] {
        let x = speech(f0, 2.5, SR);
        let base = median_pitch(&x, SR);
        for st in [-7.0f32, -3.0, 4.0, 8.0] {
            let y = render(&mut voice(&[("pitch", st)], Quality::Balanced), &x);
            let got = 12.0 * (median_pitch(&y, SR) / base).log2();
            assert!((got - st).abs() < 0.8, "{f0} Hz speaker, asked {st} st, got {got:.2}");
        }
    }
}

#[test]
fn formants_move_without_moving_pitch() {
    let x = speech(130.0, 2.5, SR);
    let base = median_pitch(&x, SR);
    let centroid = |x: &[f32]| {
        let b = bands(x, SR, 24);
        let w: Vec<f32> = b.iter().map(|d| 10f32.powf(d / 10.0)).collect();
        w.iter().enumerate().map(|(i, w)| i as f32 * w).sum::<f32>() / w.iter().sum::<f32>()
    };
    let c0 = centroid(&x);
    for (st, up) in [(5.0, true), (-5.0, false)] {
        let y = render(&mut voice(&[("formant", st)], Quality::Balanced), &x);
        let shift = 12.0 * (median_pitch(&y, SR) / base).log2();
        assert!(shift.abs() < 0.5, "formant {st} moved pitch by {shift}");
        assert_eq!(centroid(&y) > c0, up, "formant {st} moved resonances the wrong way");
    }
}

#[test]
fn monotone_flattens_and_intonation_expands() {
    let x = speech(130.0, 3.0, SR);
    let spread = |y: &[f32]| {
        let v: Vec<f32> = y.chunks(2400).filter(|c| c.len() == 2400).filter_map(|c| pitch(c, SR)).map(|f| f.log2() * 12.0).collect();
        let m = v.iter().sum::<f32>() / v.len() as f32;
        (v.iter().map(|f| (f - m).abs()).sum::<f32>()) / v.len() as f32
    };
    let natural = spread(&render(&mut voice(&[("pitch", 0.01)], Quality::Balanced), &x));
    let flat = spread(&render(&mut voice(&[("monotone", 1.0), ("note", 120.0)], Quality::Balanced), &x));
    let wide = spread(&render(&mut voice(&[("intonation", 1.8)], Quality::Balanced), &x));
    assert!(flat < natural * 0.5, "flat {flat} natural {natural}");
    assert!(wide > natural * 1.25, "wide {wide} natural {natural}");
}

#[test]
fn library_is_complete_and_well_formed() {
    let lib = library::bundled();
    assert_eq!(lib.len(), library::bundled_json().len(), "a bundled preset failed to parse");
    let count = |k| lib.iter().filter(|p| p.kind == k).count();
    assert!(count(Kind::Voice) >= 24);
    assert!(count(Kind::Soundspace) >= 8);
    assert!(count(Kind::Timeline) >= 1);
    let ids: BTreeSet<_> = lib.iter().map(|p| &p.id).collect();
    let names: BTreeSet<_> = lib.iter().map(|p| &p.name).collect();
    let chains: BTreeSet<_> = lib.iter().map(|p| format!("{:?}", p.chain)).collect();
    assert_eq!((ids.len(), names.len(), chains.len()), (lib.len(), lib.len(), lib.len()));
    for p in &lib {
        assert!(p.description.len() > 20 && !p.tags.is_empty(), "{} needs a description and tags", p.id);
    }
}

/// Spectrum, pitch, modulation and tail, each scaled so that 1.0 is a clearly audible change.
fn features(p: &Preset) -> Vec<f32> {
    let x = speech(130.0, 2.4, SR);
    let y = render(&mut Chain::from_preset(p, 1.0, SR, Quality::Balanced), &x);
    let mut f: Vec<f32> = bands(&y[..x.len()], SR, 20);
    let mean = f.iter().sum::<f32>() / f.len() as f32;
    f.iter_mut().for_each(|v| *v = (*v - mean) / 6.0);
    f.push(median_pitch(&y, SR).max(30.0).log2() * 6.0);
    // Fast loudness movement (tremolo, stutter, crackle) and energy after speech stops.
    let env: Vec<f32> = y[..x.len()].chunks(240).map(|c| 20.0 * rms(c).max(1e-4).log10()).collect();
    f.push(env.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f32>() / env.len() as f32);
    f.push(20.0 * rms(&y[y.len() - 9000..]).max(1e-4).log10() / 10.0);
    f
}

#[test]
fn no_two_voices_sound_the_same() {
    for kind in [Kind::Voice, Kind::Soundspace] {
        let lib: Vec<_> = library::bundled().into_iter().filter(|p| p.kind == kind).collect();
        let f: Vec<_> = lib.iter().map(features).collect();
        let mut closest = (f32::MAX, String::new());
        for i in 0..lib.len() {
            for j in 0..i {
                let d = f[i].iter().zip(&f[j]).map(|(a, b)| (a - b).powi(2)).sum::<f32>().sqrt();
                if d < closest.0 {
                    closest = (d, format!("{} / {}", lib[i].id, lib[j].id));
                }
            }
        }
        println!("closest {kind:?} pair: {} at {:.2}", closest.1, closest.0);
        assert!(closest.0 > 0.8, "{} differ by only {:.2}", closest.1, closest.0);
    }
}

#[test]
fn intensity_zero_is_close_to_the_original() {
    let x = speech(130.0, 1.5, SR);
    for p in library::bundled().iter().filter(|p| p.kind == Kind::Voice) {
        let mut c = Chain::from_preset(p, 0.0, SR, Quality::Balanced);
        let y = render(&mut c, &x);
        let shift = 12.0 * (median_pitch(&y, SR) / median_pitch(&x, SR)).log2();
        assert!(shift.abs() < 0.6, "{} still shifts by {shift} st at zero intensity", p.id);
    }
}
