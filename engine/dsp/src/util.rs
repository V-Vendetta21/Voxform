//! Small building blocks shared by every stage. Nothing here allocates after construction.

use std::f32::consts::PI;

/// Largest slice a [`crate::stages::Stage`] is ever asked to process at once. Control values are
/// updated once per block, so this also sets the control rate (1.5 kHz at 48 kHz).
pub const MAX_BLOCK: usize = 32;

#[inline]
pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

#[inline]
pub fn gain_to_db(gain: f32) -> f32 {
    20.0 * gain.max(1e-9).log10()
}

#[inline]
pub fn semitones_to_ratio(st: f32) -> f32 {
    2f32.powf(st / 12.0)
}

/// Kills denormals in feedback paths; they cost an order of magnitude more CPU on x86.
#[inline]
pub fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

/// One-pole smoothed parameter, advanced once per block.
#[derive(Clone, Copy, Debug)]
pub struct Smooth {
    cur: f32,
    target: f32,
    coef: f32,
}

impl Smooth {
    pub fn new(value: f32, sample_rate: f32, time_ms: f32) -> Self {
        let blocks = (time_ms * 0.001 * sample_rate / MAX_BLOCK as f32).max(1e-3);
        Self { cur: value, target: value, coef: 1.0 - (-1.0 / blocks).exp() }
    }
    #[inline]
    pub fn set(&mut self, target: f32) {
        self.target = target;
    }
    #[inline]
    pub fn snap(&mut self) {
        self.cur = self.target;
    }
    #[inline]
    pub fn target(&self) -> f32 {
        self.target
    }
    #[inline]
    pub fn value(&self) -> f32 {
        self.cur
    }
    #[inline]
    pub fn settled(&self) -> bool {
        self.cur == self.target
    }
    /// Advances one block and returns `(value_at_start, value_at_end)` for linear ramps.
    #[inline]
    pub fn step(&mut self) -> (f32, f32) {
        let from = self.cur;
        let next = from + (self.target - from) * self.coef;
        self.cur = if (self.target - next).abs() <= 1e-5 * (1.0 + self.target.abs()) {
            self.target
        } else {
            next
        };
        (from, self.cur)
    }
}

/// Applies `f(sample, gain)` with a gain ramped linearly over the block.
#[inline]
pub fn ramp(buf: &mut [f32], (from, to): (f32, f32), mut f: impl FnMut(&mut f32, f32)) {
    let inc = (to - from) / buf.len().max(1) as f32;
    let mut g = from;
    for x in buf {
        g += inc;
        f(x, g);
    }
}

/// xorshift32: deterministic so renders are reproducible in tests.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in `[-1, 1)`.
    #[inline]
    pub fn bipolar(&mut self) -> f32 {
        self.next_u32() as i32 as f32 / 2_147_483_648.0
    }
    /// Uniform in `[0, 1)`.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
}

/// Transposed direct form II biquad with RBJ cookbook designs.
#[derive(Clone, Copy, Debug, Default)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    pub fn identity() -> Self {
        Self { b0: 1.0, ..Default::default() }
    }
    #[inline]
    fn set(&mut self, b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) {
        let n = 1.0 / a0;
        self.b0 = b0 * n;
        self.b1 = b1 * n;
        self.b2 = b2 * n;
        self.a1 = a1 * n;
        self.a2 = a2 * n;
    }
    fn omega(sr: f32, hz: f32) -> (f32, f32) {
        let w = 2.0 * PI * hz.clamp(5.0, sr * 0.47) / sr;
        (w.sin(), w.cos())
    }
    pub fn lowpass(&mut self, sr: f32, hz: f32, q: f32) {
        let (s, c) = Self::omega(sr, hz);
        let a = s / (2.0 * q);
        self.set((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a);
    }
    pub fn highpass(&mut self, sr: f32, hz: f32, q: f32) {
        let (s, c) = Self::omega(sr, hz);
        let a = s / (2.0 * q);
        self.set((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + a, -2.0 * c, 1.0 - a);
    }
    /// Constant 0 dB peak gain band-pass.
    pub fn bandpass(&mut self, sr: f32, hz: f32, q: f32) {
        let (s, c) = Self::omega(sr, hz);
        let a = s / (2.0 * q);
        self.set(a, 0.0, -a, 1.0 + a, -2.0 * c, 1.0 - a);
    }
    pub fn peak(&mut self, sr: f32, hz: f32, q: f32, db: f32) {
        let (s, c) = Self::omega(sr, hz);
        let g = 10f32.powf(db / 40.0);
        let a = s / (2.0 * q);
        self.set(1.0 + a * g, -2.0 * c, 1.0 - a * g, 1.0 + a / g, -2.0 * c, 1.0 - a / g);
    }
    pub fn low_shelf(&mut self, sr: f32, hz: f32, db: f32) {
        let (s, c) = Self::omega(sr, hz);
        let g = 10f32.powf(db / 40.0);
        let k = 2.0 * g.sqrt() * s * std::f32::consts::FRAC_1_SQRT_2;
        self.set(
            g * ((g + 1.0) - (g - 1.0) * c + k),
            2.0 * g * ((g - 1.0) - (g + 1.0) * c),
            g * ((g + 1.0) - (g - 1.0) * c - k),
            (g + 1.0) + (g - 1.0) * c + k,
            -2.0 * ((g - 1.0) + (g + 1.0) * c),
            (g + 1.0) + (g - 1.0) * c - k,
        );
    }
    pub fn high_shelf(&mut self, sr: f32, hz: f32, db: f32) {
        let (s, c) = Self::omega(sr, hz);
        let g = 10f32.powf(db / 40.0);
        let k = 2.0 * g.sqrt() * s * std::f32::consts::FRAC_1_SQRT_2;
        self.set(
            g * ((g + 1.0) + (g - 1.0) * c + k),
            -2.0 * g * ((g - 1.0) + (g + 1.0) * c),
            g * ((g + 1.0) + (g - 1.0) * c - k),
            (g + 1.0) - (g - 1.0) * c + k,
            2.0 * ((g - 1.0) - (g + 1.0) * c),
            (g + 1.0) - (g - 1.0) * c - k,
        );
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush(self.b2 * x - self.a2 * y);
        y
    }
    #[inline]
    pub fn process(&mut self, buf: &mut [f32]) {
        for x in buf {
            *x = self.tick(*x);
        }
    }
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

/// One-pole low-pass used for damping and tone controls.
#[derive(Clone, Copy, Debug, Default)]
pub struct OnePole {
    a: f32,
    z: f32,
}

impl OnePole {
    pub fn set_hz(&mut self, sr: f32, hz: f32) {
        self.a = 1.0 - (-2.0 * PI * hz.clamp(1.0, sr * 0.49) / sr).exp();
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        self.z = flush(self.z + self.a * (x - self.z));
        self.z
    }
    pub fn reset(&mut self) {
        self.z = 0.0;
    }
}

/// Power-of-two ring with fractional reads.
#[derive(Clone, Debug)]
pub struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    w: usize,
}

impl DelayLine {
    pub fn new(max_samples: usize) -> Self {
        let n = (max_samples + 4).next_power_of_two();
        Self { buf: vec![0.0; n], mask: n - 1, w: 0 }
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.w = (self.w + 1) & self.mask;
        self.buf[self.w] = flush(x);
    }
    /// Reads `d` samples behind the most recent push (0 = the sample just written).
    #[inline]
    pub fn read(&self, d: usize) -> f32 {
        self.buf[(self.w + self.buf.len() - d.min(self.mask)) & self.mask]
    }
    #[inline]
    pub fn read_frac(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, (self.mask - 2) as f32);
        let i = d as usize;
        let f = d - i as f32;
        let a = self.read(i);
        a + (self.read(i + 1) - a) * f
    }
    pub fn reset(&mut self) {
        self.buf.fill(0.0);
    }
}

/// Four-point, third-order Hermite interpolation.
#[inline]
pub fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    ((a * t - (w + a)) * t + c) * t + x0
}

/// Peak envelope with separate attack and release, one coefficient pair per instance.
#[derive(Clone, Copy, Debug, Default)]
pub struct Envelope {
    pub atk: f32,
    pub rel: f32,
    z: f32,
}

impl Envelope {
    pub fn new(sr: f32, attack_ms: f32, release_ms: f32) -> Self {
        let mut e = Self::default();
        e.set_times(sr, attack_ms, release_ms);
        e
    }
    pub fn set_times(&mut self, sr: f32, attack_ms: f32, release_ms: f32) {
        self.atk = 1.0 - (-1.0 / (attack_ms.max(0.01) * 0.001 * sr)).exp();
        self.rel = 1.0 - (-1.0 / (release_ms.max(0.01) * 0.001 * sr)).exp();
    }
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let k = if x > self.z { self.atk } else { self.rel };
        self.z = flush(self.z + k * (x - self.z));
        self.z
    }
    pub fn value(&self) -> f32 {
        self.z
    }
    pub fn reset(&mut self) {
        self.z = 0.0;
    }
}

/// Phase accumulator in cycles.
#[derive(Clone, Copy, Debug, Default)]
pub struct Phase(pub f32);

impl Phase {
    #[inline]
    pub fn tick(&mut self, inc: f32) -> f32 {
        self.0 += inc;
        self.0 -= self.0.floor();
        self.0
    }
}

/// `sin(2πx)` through a parabola with one refinement step; under 0.1 % error, much cheaper than libm.
#[inline]
pub fn sin_cycle(phase: f32) -> f32 {
    let x = phase - phase.floor() - 0.5;
    let y = -(8.0 * x - 16.0 * x * x.abs());
    0.775 * y + 0.225 * y * y.abs()
}

/// Two biquads in series.
#[inline]
pub fn tick2(f: &mut [Biquad; 2], x: f32) -> f32 {
    let y = f[0].tick(x);
    f[1].tick(y)
}
