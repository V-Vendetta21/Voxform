#![allow(dead_code)]
//! Deterministic speech-like signal: a pulse train through moving formants, with fricatives and
//! pauses. Generated, so there are no recordings (and no licences) in the test suite.

use voxform_dsp::util::{Biquad, Rng};

pub const SR: f32 = 48_000.0;

const VOWELS: [[f32; 3]; 5] =
    [[730.0, 1090.0, 2440.0], [270.0, 2290.0, 3010.0], [300.0, 870.0, 2240.0], [530.0, 1840.0, 2480.0], [570.0, 840.0, 2410.0]];

pub fn speech(f0: f32, seconds: f32, sr: f32) -> Vec<f32> {
    let n = (seconds * sr) as usize;
    let mut rng = Rng::new(99);
    let mut f = [Biquad::identity(); 3];
    let mut hiss = Biquad::identity();
    hiss.bandpass(sr, 5200.0, 1.2);
    let mut ph = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / sr;
        let syl = t / 0.28;
        let (k, u) = (syl as usize, syl.fract());
        if i % 64 == 0 {
            let (a, b) = (VOWELS[k % 5], VOWELS[(k + 1) % 5]);
            for (q, b1) in f.iter_mut().zip(0..3) {
                q.bandpass(sr, a[b1] + (b[b1] - a[b1]) * u, 6.0 + b1 as f32 * 2.0);
            }
        }
        let hz = f0 * (1.0 + 0.12 * (t * 4.1).sin() + 0.05 * (t * 1.3).sin());
        ph += hz / sr;
        let pulse = if ph >= 1.0 {
            ph -= 1.0;
            1.0
        } else {
            0.0
        };
        let env = (u * 14.0).min(1.0) * ((0.78 - u) * 14.0).clamp(0.0, 1.0);
        let pause = if k % 7 == 6 { 0.0 } else { 1.0 };
        let src = pulse * 9.0;
        let v: f32 = f.iter_mut().zip([1.0, 0.6, 0.35]).map(|(q, g)| q.tick(src) * g).sum();
        let s = hiss.tick(rng.bipolar()) * if u > 0.8 { 0.25 } else { 0.0 };
        out.push((v * env + s) * pause * 0.5);
    }
    out
}

/// Autocorrelation pitch at one spot, in Hz.
pub fn pitch(x: &[f32], sr: f32) -> Option<f32> {
    let (lo, hi) = ((sr / 900.0) as usize, (sr / 45.0) as usize);
    let n = x.len().checked_sub(hi)?;
    let e: f32 = x[..n].iter().map(|v| v * v).sum();
    if (e / n as f32).sqrt() < 0.004 {
        return None;
    }
    let r: Vec<f32> = (lo..hi)
        .map(|l| {
            let e2: f32 = x[l..l + n].iter().map(|v| v * v).sum();
            x[..n].iter().zip(&x[l..]).map(|(a, b)| a * b).sum::<f32>() / (e * e2).sqrt().max(1e-9)
        })
        .collect();
    let max = r.iter().cloned().fold(0.0, f32::max);
    if max < 0.6 {
        return None;
    }
    // First strong peak rather than the strongest, which may be a multiple of the period.
    let i = (1..r.len() - 1).find(|&i| r[i] > 0.88 * max && r[i] >= r[i - 1] && r[i] >= r[i + 1])?;
    Some(sr / (lo + i) as f32)
}

pub fn median_pitch(x: &[f32], sr: f32) -> f32 {
    let win = (sr * 0.06) as usize;
    let mut v: Vec<f32> = x
        .chunks((sr * 0.02) as usize)
        .scan(0, |at, c| {
            let i = *at;
            *at += c.len();
            Some(i)
        })
        .filter_map(|i| x.get(i..i + win).and_then(|w| pitch(w, sr)))
        .collect();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

/// Mean band energies in dB over `n` log-spaced bands, for comparing spectra.
pub fn bands(x: &[f32], sr: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|k| {
            let hz = 110.0 * (9000.0f32 / 110.0).powf(k as f32 / (n - 1) as f32);
            let mut f = [Biquad::identity(); 2];
            f.iter_mut().for_each(|b| b.bandpass(sr, hz, 4.0));
            let e: f32 = x
                .iter()
                .map(|v| {
                    let y = f[0].tick(*v);
                    f[1].tick(y).powi(2)
                })
                .sum();
            10.0 * (e / x.len() as f32).max(1e-12).log10()
        })
        .collect()
}
