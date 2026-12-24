//! Filter-bank effects: a channel vocoder and a breath layer that follows the voice.

use super::Stage;
use crate::util::*;

fn smooth_all<const N: usize>(init: &[f32], sr: f32, ms: f32) -> [Smooth; N] {
    std::array::from_fn(|i| Smooth::new(init[i], sr, ms))
}

struct Band {
    ana: [Biquad; 2],
    syn: [Biquad; 2],
    env: Envelope,
}

impl Band {
    fn new(sr: f32, hz: f32, q: f32) -> Self {
        let mut b = Biquad::identity();
        b.bandpass(sr, hz, q);
        Self { ana: [b; 2], syn: [b; 2], env: Envelope::new(sr, 3.0, 18.0) }
    }
    fn reset(&mut self) {
        self.ana.iter_mut().chain(&mut self.syn).for_each(Biquad::reset);
        self.env.reset();
    }
}

fn bank(sr: f32, n: usize, lo: f32, hi: f32) -> Vec<Band> {
    let ratio = (hi / lo).powf(1.0 / (n - 1) as f32);
    let q = 1.05 / (ratio.sqrt() - 1.0 / ratio.sqrt());
    (0..n).map(|i| Band::new(sr, lo * ratio.powi(i as i32), q)).collect()
}

/// Naive saw with a two-sample polynomial correction at the wrap (PolyBLEP).
#[inline]
fn saw(ph: f32, inc: f32) -> f32 {
    let mut y = 2.0 * ph - 1.0;
    if ph < inc {
        let t = ph / inc;
        y -= t + t - t * t - 1.0;
    } else if ph > 1.0 - inc {
        let t = (ph - 1.0) / inc;
        y -= t * t + t + t + 1.0;
    }
    y
}

const BANDS: usize = 18;

pub struct Vocoder {
    sr: f32,
    p: [Smooth; 6],
    carrier: u8,
    bands: Vec<Band>,
    osc: [Phase; 4],
    rng: Rng,
    sib: Biquad,
    last_release: f32,
}

impl Vocoder {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        // Order in the spec table: carrier, note, spread, noise, smear, clarity, mix.
        let mut sib = Biquad::identity();
        sib.highpass(sr, 4800.0, 0.8);
        Self {
            sr,
            p: smooth_all(&init[1..7], sr, 30.0),
            carrier: init[0] as u8,
            bands: bank(sr, BANDS, 130.0, 7200.0),
            osc: [Phase(0.0), Phase(0.31), Phase(0.57), Phase(0.83)],
            rng: Rng::new(0x9e37),
            sib,
            last_release: -1.0,
        }
    }
}

impl Stage for Vocoder {
    fn set(&mut self, i: usize, v: f32) {
        if i > 0 {
            self.p[i - 1].set(v);
        }
    }
    fn process(&mut self, buf: &mut [f32]) {
        let [note, spread, noise, smear, clarity]: [f32; 5] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[5].step();
        if (smear - self.last_release).abs() > 0.5 {
            self.last_release = smear;
            for b in &mut self.bands {
                b.env.set_times(self.sr, 2.0 + smear * 0.08, smear);
            }
        }
        // Chord voicing: unison detune at 0, opening to root, fifth, octave, tenth at 1.
        let ratio = [1.0, 1.0 + 0.004 + spread * 0.494, 1.0 - 0.005 + spread * 1.005, 1.0 + 0.009 + spread * 1.511];
        let inc = ratio.map(|r| (note * r / self.sr).min(0.4));
        let Self { bands, osc, rng, sib, carrier, .. } = self;
        ramp(buf, mix, |x, m| {
            let n = rng.bipolar();
            let mut c = 0.0;
            match *carrier {
                0 => {
                    for k in 0..4 {
                        c += saw(osc[k].tick(inc[k]), inc[k]);
                    }
                    c *= 0.42;
                }
                1 => {
                    for k in 0..4 {
                        let ph = osc[k].tick(inc[k]);
                        c += saw(ph, inc[k]) - saw((ph + 0.18).fract(), inc[k]);
                    }
                    c *= 0.42;
                }
                _ => c = n * 0.9,
            }
            c += (n - c) * noise;
            let mut wet = 0.0;
            for b in bands.iter_mut() {
                let a = tick2(&mut b.ana, *x);
                let e = b.env.tick(a.abs());
                wet += tick2(&mut b.syn, c * e);
            }
            let s = sib.tick(*x);
            let wet = wet * 44.0 + s * clarity;
            *x += (wet - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.bands.iter_mut().for_each(Band::reset);
        self.sib.reset();
    }
}

/// Adds air that follows the spectral envelope of the voice, or replaces it for a whisper.
pub struct Breath {
    p: [Smooth; 3],
    bands: Vec<Band>,
    rng: Rng,
}

impl Breath {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        // Order in the spec table: amount, tilt, whisper.
        Self { p: smooth_all(init, sr, 30.0), bands: bank(sr, 12, 380.0, 9800.0), rng: Rng::new(0x1234_5677) }
    }
}

impl Stage for Breath {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let amount = self.p[0].step();
        let tilt = self.p[1].step().1;
        let whisper = self.p[2].step().1;
        if amount.0 == 0.0 && amount.1 == 0.0 && whisper < 1e-4 {
            return;
        }
        let n = self.bands.len();
        let mut weight = [0.0f32; 16];
        for (k, w) in weight.iter_mut().enumerate().take(n) {
            // Aspiration noise is strongest up high; tilt decides by how much.
            let pos = k as f32 / (n - 1) as f32;
            *w = db_to_gain((pos - 0.5) * 24.0 * tilt) * (1.0 + pos * 2.2);
        }
        let Self { bands, rng, .. } = self;
        ramp(buf, amount, |x, a| {
            let noise = rng.bipolar();
            let mut air = 0.0;
            for (k, b) in bands.iter_mut().enumerate() {
                let y = tick2(&mut b.ana, *x);
                let e = b.env.tick(y.abs());
                air += tick2(&mut b.syn, noise * e) * weight[k];
            }
            *x = *x * (1.0 - whisper) + air * 5.0 * a.max(whisper * 0.8);
        });
    }
    fn reset(&mut self) {
        self.bands.iter_mut().for_each(Band::reset);
    }
}
