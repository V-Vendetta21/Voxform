//! Saturation, digital degradation and modulation that adds new partials.

use super::Stage;
use crate::util::*;

fn smooth_all<const N: usize>(init: &[f32], sr: f32, ms: f32) -> [Smooth; N] {
    std::array::from_fn(|i| Smooth::new(init[i], sr, ms))
}

const HB: usize = 23;

/// Linear-phase half-band low-pass used to run the waveshaper at twice the sample rate.
fn half_band() -> [f32; HB] {
    let mut h = [0.0; HB];
    let m = (HB / 2) as f32;
    let mut sum = 0.0;
    for (i, c) in h.iter_mut().enumerate() {
        let x = i as f32 - m;
        let sinc = if x == 0.0 { 0.5 } else { (std::f32::consts::PI * x * 0.5).sin() / (std::f32::consts::PI * x) };
        let u = i as f32 / (HB - 1) as f32;
        let win = 0.42 - 0.5 * (2.0 * std::f32::consts::PI * u).cos() + 0.08 * (4.0 * std::f32::consts::PI * u).cos();
        *c = sinc * win;
        sum += *c;
    }
    h.iter_mut().for_each(|c| *c /= sum);
    h
}

struct Fir {
    z: [f32; HB],
    i: usize,
}

impl Fir {
    fn new() -> Self {
        Self { z: [0.0; HB], i: 0 }
    }
    #[inline]
    fn tick(&mut self, h: &[f32; HB], x: f32) -> f32 {
        self.z[self.i] = x;
        let mut acc = 0.0;
        let mut j = self.i;
        for c in h {
            acc += c * self.z[j];
            j = if j == 0 { HB - 1 } else { j - 1 };
        }
        self.i = if self.i + 1 == HB { 0 } else { self.i + 1 };
        acc
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    Soft,
    Tube,
    Fold,
    Hard,
}

/// Two-times oversampled waveshaper with automatic level compensation.
pub struct Drive {
    p: [Smooth; 3],
    sr: f32,
    shape: Shape,
    h: [f32; HB],
    up: Fir,
    down: Fir,
    dry: DelayLine,
    tone: OnePole,
    dc: Biquad,
    env_in: Envelope,
    env_out: Envelope,
}

impl Drive {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let mut dc = Biquad::identity();
        dc.highpass(sr, 25.0, 0.7);
        Self {
            // Order in the spec table: drive, shape, tone, mix.
            p: smooth_all(&[init[0], init[2], init[3]], sr, 20.0),
            sr,
            shape: match init[1] as i32 {
                0 => Shape::Soft,
                1 => Shape::Tube,
                2 => Shape::Fold,
                _ => Shape::Hard,
            },
            h: half_band(),
            up: Fir::new(),
            down: Fir::new(),
            dry: DelayLine::new(64),
            tone: OnePole::default(),
            dc,
            env_in: Envelope::new(sr, 8.0, 120.0),
            env_out: Envelope::new(sr, 8.0, 120.0),
        }
    }
    #[inline]
    fn shape(kind: Shape, x: f32) -> f32 {
        match kind {
            Shape::Soft => x / (1.0 + x.abs()),
            Shape::Tube => {
                // Asymmetric: even harmonics on the positive half.
                let y = x + 0.28;
                y / (1.0 + if y > 0.0 { 0.75 * y } else { -1.6 * y }) - 0.231
            }
            Shape::Fold => sin_cycle(x * 0.25),
            Shape::Hard => (x * 1.2).clamp(-0.8, 0.8),
        }
    }
}

impl Stage for Drive {
    fn set(&mut self, i: usize, v: f32) {
        match i {
            0 => self.p[0].set(v),
            2 => self.p[1].set(v),
            3 => self.p[2].set(v),
            _ => {}
        }
    }
    fn latency(&self) -> usize {
        HB / 2
    }
    fn process(&mut self, buf: &mut [f32]) {
        let g = db_to_gain(self.p[0].step().1);
        let tone = self.p[1].step().1;
        let mix = self.p[2].step();
        self.tone.set_hz(self.sr, tone);
        let kind = self.shape;
        let Self { h, up, down, dry, tone, dc, env_in, env_out, .. } = self;
        ramp(buf, mix, |x, m| {
            dry.push(*x);
            let d = dry.read(HB / 2);
            let a = Self::shape(kind, up.tick(h, *x * 2.0) * g);
            let b = Self::shape(kind, up.tick(h, 0.0) * g);
            let _ = down.tick(h, a);
            let y = tone.tick(dc.tick(down.tick(h, b)));
            // Match the driven level to the clean one so "more drive" is not just "louder".
            let (ei, eo) = (env_in.tick(d.abs()), env_out.tick(y.abs()));
            let comp = ((ei + 1e-4) / (eo + 1e-4)).min(6.0);
            *x = d + (y * comp - d) * m;
        });
    }
    fn reset(&mut self) {
        self.up = Fir::new();
        self.down = Fir::new();
        self.dry.reset();
        self.tone.reset();
        self.dc.reset();
        self.env_in.reset();
        self.env_out.reset();
    }
}

/// Bit-depth and sample-rate reduction. Aliasing is intentional here.
pub struct Crush {
    sr: f32,
    p: [Smooth; 3],
    phase: f32,
    held: f32,
}

impl Crush {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        Self { sr, p: smooth_all(init, sr, 20.0), phase: 1.0, held: 0.0 }
    }
}

impl Stage for Crush {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let levels = 2f32.powf(self.p[0].step().1 - 1.0);
        let inc = (self.p[1].step().1 / self.sr).min(1.0);
        let mix = self.p[2].step();
        let (phase, held) = (&mut self.phase, &mut self.held);
        ramp(buf, mix, |x, m| {
            *phase += inc;
            if *phase >= 1.0 {
                *phase -= 1.0;
                *held = (*x * levels).round() / levels;
            }
            *x += (*held - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.held = 0.0;
    }
}

/// Polyphase IIR Hilbert pair (coefficients by Olli Niemitalo) for single-sideband shifting.
struct Hilbert {
    a: [[f32; 5]; 4],
    b: [[f32; 5]; 4],
    delay: f32,
}

const HA: [f32; 4] = [0.692_387_8, 0.936_065_4, 0.988_229_5, 0.998_748_8];
const HB_COEF: [f32; 4] = [0.402_192_1, 0.856_171_1, 0.972_290_9, 0.995_288_5];

impl Hilbert {
    fn new() -> Self {
        Self { a: [[0.0; 5]; 4], b: [[0.0; 5]; 4], delay: 0.0 }
    }
    #[inline]
    fn section(z: &mut [f32; 5], c: f32, x: f32) -> f32 {
        // y[n] = c² (x[n] + y[n-2]) − x[n-2]
        let y = c * c * (x + z[3]) - z[1];
        z[1] = z[0];
        z[0] = x;
        z[3] = z[2];
        z[2] = flush(y);
        y
    }
    #[inline]
    fn tick(&mut self, x: f32) -> (f32, f32) {
        let mut i = x;
        for (z, c) in self.a.iter_mut().zip(HA) {
            i = Self::section(z, c, i);
        }
        let mut q = x;
        for (z, c) in self.b.iter_mut().zip(HB_COEF) {
            q = Self::section(z, c, q);
        }
        let i_delayed = self.delay;
        self.delay = i;
        (i_delayed, q)
    }
}

/// Ring modulator, or a true frequency shifter that moves every partial by the same amount.
pub struct Ring {
    sr: f32,
    p: [Smooth; 4],
    shift: bool,
    phase: Phase,
    lfo: Phase,
    hilbert: Hilbert,
}

impl Ring {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        // Order in the spec table: mode, hz, wobble, wobble_rate, mix.
        Self {
            sr,
            p: smooth_all(&init[1..5], sr, 30.0),
            shift: init[0] >= 0.5,
            phase: Phase::default(),
            lfo: Phase::default(),
            hilbert: Hilbert::new(),
        }
    }
}

impl Stage for Ring {
    fn set(&mut self, i: usize, v: f32) {
        if i > 0 {
            self.p[i - 1].set(v);
        }
    }
    fn process(&mut self, buf: &mut [f32]) {
        let hz = self.p[0].step().1;
        let wobble = self.p[1].step().1;
        let rate = self.p[2].step().1;
        let mix = self.p[3].step();
        let l = sin_cycle(self.lfo.tick(rate * buf.len() as f32 / self.sr));
        let inc = hz * (1.0 + wobble * l) / self.sr;
        let (phase, hilbert, shift) = (&mut self.phase, &mut self.hilbert, self.shift);
        ramp(buf, mix, |x, m| {
            let ph = phase.tick(inc);
            let wet = if shift {
                let (i, q) = hilbert.tick(*x);
                i * sin_cycle(ph + 0.25) + q * sin_cycle(ph)
            } else {
                *x * sin_cycle(ph) * 1.3
            };
            *x += (wet - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.hilbert = Hilbert::new();
    }
}

/// Amplitude modulation: tremolo, chopper or an unreliable link.
pub struct Tremolo {
    sr: f32,
    p: [Smooth; 2],
    shape: u8,
    phase: Phase,
    level: f32,
    target: f32,
    rng: Rng,
}

impl Tremolo {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        Self {
            sr,
            p: smooth_all(&init[..2], sr, 30.0),
            shape: init[2] as u8,
            phase: Phase::default(),
            level: 1.0,
            target: 1.0,
            rng: Rng::new(77),
        }
    }
}

impl Stage for Tremolo {
    fn set(&mut self, i: usize, v: f32) {
        if i < 2 {
            self.p[i].set(v);
        }
    }
    fn process(&mut self, buf: &mut [f32]) {
        let inc = self.p[0].step().1 / self.sr;
        let depth = self.p[1].step();
        // 0.7 ms slew keeps square and random shapes click-free.
        let slew = 1.0 - (-1.0 / (0.0007 * self.sr)).exp();
        let Self { shape, phase, level, target, rng, .. } = self;
        ramp(buf, depth, |x, d| {
            let before = phase.0;
            let ph = phase.tick(inc);
            match *shape {
                0 => *target = 0.5 + 0.5 * sin_cycle(ph),
                1 => *target = if ph < 0.5 { 1.0 } else { 0.0 },
                _ => {
                    if ph < before {
                        *target = if rng.unit() < 0.3 { 0.0 } else { 0.55 + 0.45 * rng.unit() };
                    }
                }
            }
            *level += (*target - *level) * slew;
            *x *= 1.0 - d * (1.0 - *level);
        });
    }
    fn reset(&mut self) {
        self.level = 1.0;
    }
}

/// Repeats short slices of recent audio at random and occasionally plays them backwards.
pub struct Glitch {
    sr: f32,
    p: [Smooth; 5],
    line: DelayLine,
    clock: f32,
    rng: Rng,
    /// Remaining samples in the active slice sequence, 0 when idle.
    left: usize,
    slice: usize,
    pos: usize,
    offset: usize,
    reverse: bool,
    fade: f32,
}

impl Glitch {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        Self {
            sr,
            p: smooth_all(init, sr, 20.0),
            line: DelayLine::new((sr * 1.2) as usize),
            clock: 0.0,
            rng: Rng::new(0x6c69_7463),
            left: 0,
            slice: 1,
            pos: 0,
            offset: 0,
            reverse: false,
            fade: 0.0,
        }
    }
}

impl Stage for Glitch {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let [rate, chance, length, rev]: [f32; 4] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[4].step();
        let sr = self.sr;
        let ms = (sr * 0.001).max(1.0);
        let step = 1.0 / (2.0 * ms);
        let Self { line, clock, rng, left, slice, pos, offset, reverse, fade, .. } = self;
        ramp(buf, mix, |x, m| {
            line.push(*x);
            *clock += rate / sr;
            if *clock >= 1.0 {
                *clock -= 1.0;
                if *left == 0 && rng.unit() < chance {
                    *slice = ((length * ms) * (0.5 + rng.unit())).clamp(4.0 * ms, 0.24 * sr) as usize;
                    let repeats = 2 + (rng.unit() * 3.0) as usize;
                    *left = *slice * repeats;
                    *pos = 0;
                    *offset = 0;
                    *reverse = rng.unit() < rev;
                }
            }
            let mut wet = *x;
            if *left > 0 {
                // Slice ends move away from the write head as time passes, hence `offset`.
                let at = if *reverse { *pos } else { *slice - 1 - *pos };
                let s = line.read((*offset + at).min((sr * 1.1) as usize));
                let edge = (*pos).min(*slice - *pos) as f32 / (1.5 * ms);
                wet = s * edge.min(1.0);
                *offset += 1;
                *pos += 1;
                if *pos >= *slice {
                    *pos = 0;
                }
                *left -= 1;
                *fade = if *left < (2.0 * ms) as usize { (*fade - step).max(0.0) } else { (*fade + step).min(1.0) };
            } else {
                *fade = (*fade - step).max(0.0);
            }
            *x += (wet - *x) * m * *fade;
        });
    }
    fn reset(&mut self) {
        self.line.reset();
        self.left = 0;
        self.fade = 0.0;
    }
}
