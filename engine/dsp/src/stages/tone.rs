//! Tone shaping and dynamics: EQ, band filter, tuned resonator, compressor, gate.

use super::Stage;
use crate::util::*;

fn smooth_all<const N: usize>(init: &[f32], sr: f32, ms: f32) -> [Smooth; N] {
    std::array::from_fn(|i| Smooth::new(init[i], sr, ms))
}

fn moving<const N: usize>(p: &[Smooth; N]) -> bool {
    p.iter().any(|s| !s.settled())
}

/// Low shelf, one bell and high shelf.
pub struct Eq {
    sr: f32,
    p: [Smooth; 7],
    f: [Biquad; 3],
    dirty: bool,
}

impl Eq {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let mut s = Self { sr, p: smooth_all(init, sr, 20.0), f: [Biquad::identity(); 3], dirty: true };
        s.update();
        s
    }
    fn update(&mut self) {
        let v: [f32; 7] = std::array::from_fn(|i| self.p[i].value());
        self.f[0].low_shelf(self.sr, v[0], v[1]);
        self.f[1].peak(self.sr, v[2], v[4], v[3]);
        self.f[2].high_shelf(self.sr, v[5], v[6]);
        self.dirty = false;
    }
}

impl Stage for Eq {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
        self.dirty = true;
    }
    fn process(&mut self, buf: &mut [f32]) {
        if self.dirty || moving(&self.p) {
            self.p.iter_mut().for_each(|s| {
                s.step();
            });
            self.update();
        }
        for x in buf {
            let mut y = *x;
            for f in &mut self.f {
                y = f.tick(y);
            }
            *x = y;
        }
    }
    fn reset(&mut self) {
        self.f.iter_mut().for_each(Biquad::reset);
    }
}

/// Fourth-order high-pass and low-pass pair with optional resonance at both corners.
pub struct BandFilter {
    sr: f32,
    p: [Smooth; 4],
    hp: [Biquad; 2],
    lp: [Biquad; 2],
    dirty: bool,
}

impl BandFilter {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let mut s = Self {
            sr,
            p: smooth_all(init, sr, 20.0),
            hp: [Biquad::identity(); 2],
            lp: [Biquad::identity(); 2],
            dirty: true,
        };
        s.update();
        s
    }
    fn update(&mut self) {
        let (lo, hi, q) = (self.p[0].value(), self.p[1].value(), self.p[2].value());
        // Butterworth pole pair, with the resonance control sharpening the second section.
        self.hp[0].highpass(self.sr, lo, 0.541);
        self.hp[1].highpass(self.sr, lo, 1.307 + q * 5.0);
        self.lp[0].lowpass(self.sr, hi, 0.541);
        self.lp[1].lowpass(self.sr, hi, 1.307 + q * 5.0);
        self.dirty = false;
    }
}

impl Stage for BandFilter {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
        self.dirty = true;
    }
    fn process(&mut self, buf: &mut [f32]) {
        let mix = self.p[3].step();
        if self.dirty || moving(&self.p) {
            for s in &mut self.p[..3] {
                s.step();
            }
            self.update();
        }
        let (hp, lp) = (&mut self.hp, &mut self.lp);
        ramp(buf, mix, |x, m| {
            let y = tick2(lp, tick2(hp, *x));
            *x += (y - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.hp.iter_mut().chain(&mut self.lp).for_each(Biquad::reset);
    }
}

/// Two tuned feedback combs in parallel: a pipe, a bottle, a metal plate, a hollow chest.
pub struct Resonator {
    sr: f32,
    p: [Smooth; 5],
    line: [DelayLine; 2],
    damp: [OnePole; 2],
}

impl Resonator {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let n = (sr / 30.0) as usize;
        Self {
            sr,
            p: smooth_all(init, sr, 40.0),
            line: [DelayLine::new(n), DelayLine::new(n)],
            damp: [OnePole::default(); 2],
        }
    }
}

impl Stage for Resonator {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let v: [f32; 4] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[4].step();
        let hz = [v[0], v[0] * v[1]];
        let fb = v[2].clamp(0.0, 0.97);
        for d in &mut self.damp {
            d.set_hz(self.sr, v[3]);
        }
        let d = hz.map(|h| (self.sr / h.max(32.0) - 1.0).max(1.0));
        // Keeps level roughly constant as feedback rises.
        let norm = (1.0 - fb * fb).sqrt();
        let (line, damp) = (&mut self.line, &mut self.damp);
        ramp(buf, mix, |x, m| {
            let mut wet = 0.0;
            for k in 0..2 {
                let y = line[k].read_frac(d[k]);
                let fed = damp[k].tick(y) * fb + *x;
                line[k].push(fed);
                wet += fed * if k == 0 { 0.62 } else { 0.48 };
            }
            *x += (wet * norm - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.line.iter_mut().for_each(DelayLine::reset);
        self.damp.iter_mut().for_each(OnePole::reset);
    }
}

/// Feed-forward soft-knee compressor.
pub struct Compressor {
    sr: f32,
    p: [Smooth; 6],
    det: f32,
    red: Envelope,
}

impl Compressor {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        Self { sr, p: smooth_all(init, sr, 20.0), det: 0.0, red: Envelope::new(sr, init[2], init[3]) }
    }
    /// Current gain reduction in dB, for meters.
    pub fn reduction_db(&self) -> f32 {
        self.red.value()
    }
}

impl Stage for Compressor {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let v: [f32; 5] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[5].step();
        self.red.set_times(self.sr, v[2], v[3]);
        let (thr, slope) = (v[0], 1.0 - 1.0 / v[1].max(1.0));
        const KNEE: f32 = 6.0;
        // One gain computation per block: the attack is never faster than a block anyway.
        let mut peak = 0.0f32;
        for x in buf.iter() {
            peak = peak.max(x.abs());
        }
        self.det = peak.max(self.det * 0.96);
        let over = gain_to_db(self.det) - thr;
        let want = if over <= -KNEE / 2.0 {
            0.0
        } else if over >= KNEE / 2.0 {
            over * slope
        } else {
            slope * (over + KNEE / 2.0).powi(2) / (2.0 * KNEE)
        };
        let from = self.red.value();
        for _ in 0..buf.len() {
            self.red.tick(want);
        }
        let to = self.red.value();
        let makeup = v[4];
        let (g0, g1) = (db_to_gain(makeup - from), db_to_gain(makeup - to));
        let inc = (g1 - g0) / buf.len().max(1) as f32;
        let mut g = g0;
        ramp(buf, mix, |x, m| {
            g += inc;
            *x *= 1.0 + (g - 1.0) * m;
        });
    }
    fn reset(&mut self) {
        self.red.reset();
        self.det = 0.0;
    }
}

/// Downward expander with hold; closes to `range` dB instead of full silence.
pub struct Gate {
    sr: f32,
    p: [Smooth; 4],
    env: Envelope,
    hold: f32,
    gain: f32,
}

impl Gate {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        Self { sr, p: smooth_all(init, sr, 20.0), env: Envelope::new(sr, 0.5, 30.0), hold: 0.0, gain: 1.0 }
    }
    pub fn is_open(&self) -> bool {
        self.gain > 0.5
    }
}

impl Stage for Gate {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let [thr, range, hold, rel]: [f32; 4] = std::array::from_fn(|i| self.p[i].step().1);
        for x in buf.iter() {
            self.env.tick(x.abs());
        }
        let level = gain_to_db(self.env.value());
        let block = buf.len() as f32 / self.sr * 1000.0;
        // 4 dB of hysteresis stops chatter on word endings.
        if level > thr || (self.gain > 0.5 && level > thr - 4.0) {
            self.hold = hold;
        } else {
            self.hold -= block;
        }
        let target = if self.hold > 0.0 { 1.0 } else { db_to_gain(-range) };
        let ms = if target > self.gain { 1.5 } else { rel };
        let from = self.gain;
        self.gain += (target - self.gain) * (1.0 - (-block / ms.max(0.1)).exp());
        ramp(buf, (from, self.gain), |x, g| *x *= g);
    }
    fn reset(&mut self) {
        self.env.reset();
        self.gain = 1.0;
        self.hold = 0.0;
    }
}
