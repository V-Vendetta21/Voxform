//! Pitch-synchronous voice transformer.
//!
//! Instead of resampling (which moves pitch and vocal-tract resonances together and produces the
//! familiar sped-up-tape sound) this stage cuts the signal into two-period grains centred on
//! glottal pulses and re-emits them at a new rate. The spacing of the grains sets the pitch; the
//! speed each grain is read at sets the formants. The two are therefore independent.
//!
//! Working at the level of single glottal cycles also gives us effects that a plain pitch shifter
//! cannot do: flattening or exaggerating intonation, cycle-to-cycle jitter and shimmer, vocal-fry
//! style subharmonics, and extra layers that share one pitch analysis.
//!
//! Latency is constant and set by the lowest fundamental the quality mode has to support.

use super::{Quality, Stage};
use crate::util::*;

pub const PITCH: usize = 0;
pub const FORMANT: usize = 1;
pub const INTONATION: usize = 2;
pub const MONOTONE: usize = 3;
pub const NOTE: usize = 4;
pub const JITTER: usize = 5;
pub const SHIMMER: usize = 6;
pub const TREMOR: usize = 7;
pub const TREMOR_RATE: usize = 8;
pub const FRY: usize = 9;
pub const A_PITCH: usize = 10;
pub const A_LEVEL: usize = 11;
pub const B_PITCH: usize = 12;
pub const B_LEVEL: usize = 13;
pub const LAYER_FORMANT: usize = 14;
pub const N: usize = 15;

const MAX_GRAINS: usize = 24;
const MARKS: usize = 32;
/// Analysis runs on a decimated copy; 12 kHz keeps every harmonic that matters for F0.
const ANALYSIS_HZ: f32 = 12_000.0;

#[derive(Clone, Copy, Default)]
struct Grain {
    active: bool,
    /// Absolute input position of the grain centre.
    center: f64,
    /// Current offset from the centre, in output samples.
    n: f32,
    left: f32,
    right: f32,
    rate: f32,
    gain: f32,
}

#[derive(Clone)]
struct Layer {
    grains: [Grain; MAX_GRAINS],
    /// Output time of the next grain centre.
    next: f64,
    prev_half: f32,
    alternate: bool,
}

impl Layer {
    fn new() -> Self {
        Self { grains: [Grain::default(); MAX_GRAINS], next: 0.0, prev_half: 0.0, alternate: false }
    }
    fn clear(&mut self, now: f64) {
        self.grains = [Grain::default(); MAX_GRAINS];
        self.next = now;
        self.prev_half = 0.0;
    }
}

/// YIN-style detector over a decimated ring buffer.
struct Tracker {
    lp: [Biquad; 2],
    dec: usize,
    count: usize,
    buf: Vec<f32>,
    w: usize,
    hop: usize,
    window: usize,
    min_lag: usize,
    max_lag: usize,
    frame: Vec<f32>,
    diff: Vec<f32>,
    /// Period in full-rate samples.
    period: f32,
    voiced: bool,
    prev_raw: f32,
    level: f32,
}

impl Tracker {
    fn new(sr: f32, f_min: f32) -> Self {
        let dec = (sr / ANALYSIS_HZ).round().max(1.0) as usize;
        let rate = sr / dec as f32;
        let max_lag = (rate / f_min).ceil() as usize;
        let min_lag = (rate / 650.0).floor() as usize;
        let window = max_lag;
        let mut lp = [Biquad::default(); 2];
        lp[0].lowpass(sr, 1600.0, 0.541);
        lp[1].lowpass(sr, 1600.0, 1.307);
        let n = (window + max_lag + 2).next_power_of_two();
        Self {
            lp,
            dec,
            count: 0,
            buf: vec![0.0; n],
            w: 0,
            hop: 0,
            window,
            min_lag,
            max_lag,
            frame: vec![0.0; window + max_lag + 1],
            diff: vec![0.0; max_lag + 2],
            period: 0.0,
            voiced: false,
            prev_raw: 0.0,
            level: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.lp.iter_mut().for_each(Biquad::reset);
        self.voiced = false;
        self.prev_raw = 0.0;
        self.level = 0.0;
    }

    /// Returns true when a new estimate is available.
    #[inline]
    fn push(&mut self, x: f32) -> bool {
        let mut y = x;
        for f in &mut self.lp {
            y = f.tick(y);
        }
        self.count += 1;
        if self.count < self.dec {
            return false;
        }
        self.count = 0;
        self.w = (self.w + 1) & (self.buf.len() - 1);
        self.buf[self.w] = y;
        self.hop += 1;
        if self.hop < 64 {
            return false;
        }
        self.hop = 0;
        self.detect();
        true
    }

    fn detect(&mut self) {
        let len = self.frame.len();
        let mask = self.buf.len() - 1;
        let start = self.w + self.buf.len() + 1 - len;
        let mut energy = 0.0;
        for i in 0..len {
            let v = self.buf[(start + i) & mask];
            self.frame[i] = v;
            energy += v * v;
        }
        let rms = (energy / len as f32).sqrt();
        self.level = if rms > self.level { rms } else { self.level * 0.995 };
        // Absolute floor plus a floor relative to recent speech, so room tone is not "voiced".
        if rms < 0.0006 || rms < self.level * 0.03 {
            self.voiced = false;
            self.prev_raw = 0.0;
            return;
        }

        // Cumulative mean normalised difference function (de Cheveigné & Kawahara, 2002).
        let w = self.window;
        let mut running = 0.0;
        self.diff[0] = 1.0;
        for lag in 1..=self.max_lag {
            let (a, b) = (&self.frame[..w], &self.frame[lag..lag + w]);
            let mut d = 0.0;
            for (x, y) in a.iter().zip(b) {
                let e = x - y;
                d += e * e;
            }
            running += d;
            self.diff[lag] = if running > 0.0 { d * lag as f32 / running } else { 1.0 };
        }

        let threshold = if self.voiced { 0.22 } else { 0.15 };
        let mut best = 0usize;
        let mut lag = self.min_lag.max(2);
        while lag < self.max_lag {
            if self.diff[lag] < threshold {
                while lag + 1 < self.max_lag && self.diff[lag + 1] < self.diff[lag] {
                    lag += 1;
                }
                best = lag;
                break;
            }
            lag += 1;
        }
        if best == 0 {
            // Fall back to the global minimum: breathy or slightly aperiodic voicing.
            let mut min = f32::MAX;
            for l in self.min_lag.max(2)..self.max_lag {
                if self.diff[l] < min {
                    min = self.diff[l];
                    best = l;
                }
            }
            if min > if self.voiced { 0.42 } else { 0.28 } {
                self.voiced = false;
                self.prev_raw = 0.0;
                return;
            }
        }
        // Continuity: if a lag close to the last one is nearly as good, stay with it. This is what
        // stops the occasional octave flip in creaky or strongly resonant vowels.
        if self.voiced && self.prev_raw > 0.0 {
            let prev = self.prev_raw;
            let ratio = best as f32 / prev;
            if !(0.75..=1.34).contains(&ratio) {
                let lo = ((prev * 0.88) as usize).max(self.min_lag.max(2));
                let hi = ((prev * 1.12) as usize + 1).min(self.max_lag - 1);
                let mut alt = lo;
                for l in lo..=hi {
                    if self.diff[l] < self.diff[alt] {
                        alt = l;
                    }
                }
                if self.diff[alt] < self.diff[best] + 0.16 {
                    best = alt;
                }
            }
        }
        let (a, b, c) = (self.diff[best - 1], self.diff[best], self.diff[best + 1]);
        let den = a - 2.0 * b + c;
        let off = if den.abs() > 1e-9 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let lag = best as f32 + off;
        let target = lag * self.dec as f32;
        let jump = self.prev_raw == 0.0 || !(0.8..1.25).contains(&(lag / self.prev_raw));
        self.period = if jump { target } else { self.period + (target - self.period) * 0.7 };
        self.prev_raw = lag;
        self.voiced = true;
    }
}

pub struct VoiceStage {
    sr: f32,
    p: [Smooth; N],
    ring: Vec<f32>,
    mask: usize,
    /// Absolute index of the next input sample.
    t: u64,
    tracker: Tracker,
    max_period: f32,
    delay: usize,
    marks: [f64; MARKS],
    mark_count: usize,
    was_voiced: bool,
    /// Slow mean of log2(F0), the reference that `intonation` expands around.
    mean_log: f32,
    layers: [Layer; 3],
    rng: Rng,
    lfo: Phase,
    wander: f32,
    /// 0 = delayed dry signal, 1 = grain synthesis. Neutral settings stay bit-transparent.
    wet: Smooth,
}

impl VoiceStage {
    pub fn new(sr: f32, quality: Quality, init: &[f32]) -> Self {
        let f_min = match quality {
            Quality::Low => 95.0,
            Quality::Balanced => 75.0,
            Quality::High => 60.0,
        };
        let max_period = sr / f_min;
        let delay = (max_period * 1.25) as usize + 16;
        let n = (max_period as usize * 6).next_power_of_two();
        let mut p = [Smooth::new(0.0, sr, 25.0); N];
        for (s, v) in p.iter_mut().zip(init) {
            *s = Smooth::new(*v, sr, 25.0);
        }
        let mut s = Self {
            sr,
            p,
            ring: vec![0.0; n],
            mask: n - 1,
            t: 0,
            tracker: Tracker::new(sr, f_min),
            max_period,
            delay,
            marks: [0.0; MARKS],
            mark_count: 0,
            was_voiced: false,
            mean_log: 0.0,
            layers: [Layer::new(), Layer::new(), Layer::new()],
            rng: Rng::new(0x51ed_270b),
            lfo: Phase::default(),
            wander: 0.0,
            wet: Smooth::new(0.0, sr, 12.0),
        };
        s.wet.set(if s.is_neutral() { 0.0 } else { 1.0 });
        s.wet.snap();
        s
    }

    fn is_neutral(&self) -> bool {
        let v = |i: usize| self.p[i].target();
        v(PITCH).abs() < 1e-3
            && v(FORMANT).abs() < 1e-3
            && (v(INTONATION) - 1.0).abs() < 1e-3
            && v(MONOTONE) < 1e-3
            && v(JITTER) < 1e-3
            && v(SHIMMER) < 1e-3
            && v(TREMOR) < 1e-3
            && v(FRY) < 1e-3
            && v(A_LEVEL) < 1e-3
            && v(B_LEVEL) < 1e-3
    }

    #[inline]
    fn at(&self, i: i64) -> f32 {
        self.ring[i as usize & self.mask]
    }

    #[inline]
    fn read(&self, pos: f64) -> f32 {
        // Never read past what has been written; this only bites at extreme formant shifts.
        let pos = pos.min(self.t as f64 - 3.0);
        let i = pos.floor();
        let f = (pos - i) as f32;
        let i = i as i64;
        hermite(self.at(i - 1), self.at(i), self.at(i + 1), self.at(i + 2), f)
    }

    fn last_mark(&self) -> f64 {
        self.marks[(self.mark_count + MARKS - 1) % MARKS]
    }

    fn push_mark(&mut self, m: f64) {
        self.marks[self.mark_count % MARKS] = m;
        self.mark_count += 1;
        if self.mark_count >= MARKS * 2 {
            self.mark_count -= MARKS;
        }
    }

    /// Extends the chain of pitch marks as far as the available input allows.
    fn track_marks(&mut self) {
        if !self.tracker.voiced {
            self.was_voiced = false;
            self.mark_count = 0;
            return;
        }
        let p = self.tracker.period;
        let t = self.t as f64;
        if !self.was_voiced || self.mark_count == 0 {
            // First mark of a voiced run: the strongest peak in the most recent full cycle.
            let hi = (t - 0.62 * p as f64 - 2.0) as i64;
            let lo = hi - p as i64;
            let (mut best, mut at) = (-1.0, hi);
            for i in lo..=hi {
                let e = self.at(i - 1).abs() + 2.0 * self.at(i).abs() + self.at(i + 1).abs();
                if e > best {
                    best = e;
                    at = i;
                }
            }
            self.push_mark(at as f64);
            self.was_voiced = true;
        }
        let half = (p * 0.5) as i64;
        let search = (p * 0.11).max(2.0) as i64;
        loop {
            let last = self.last_mark();
            let guess = last + p as f64;
            if guess + (half + search) as f64 + 2.0 >= t {
                break;
            }
            if t - guess > self.ring.len() as f64 * 0.75 {
                // Fell too far behind (can only happen after a discontinuity): start over.
                self.mark_count = 0;
                self.was_voiced = false;
                break;
            }
            // Refine by matching this cycle against the previous one.
            let (g, l) = (guess.round() as i64, last.round() as i64);
            let (mut best, mut shift) = (f32::MIN, 0i64);
            for s in -search..=search {
                let (mut c, mut e) = (0.0f32, 1e-9f32);
                let mut k = -half;
                while k < half {
                    let a = self.at(g + s + k);
                    c += a * self.at(l + k);
                    e += a * a;
                    k += 3;
                }
                let score = c / e.sqrt() * (1.0 - 0.15 * (s as f32 / search as f32).powi(2));
                if score > best {
                    best = score;
                    shift = s;
                }
            }
            self.push_mark(guess + shift as f64);
        }
    }

    fn nearest_mark(&self, want: f64) -> Option<f64> {
        let n = self.mark_count.min(MARKS);
        let mut best: Option<f64> = None;
        for i in 0..n {
            let m = self.marks[(self.mark_count + MARKS - 1 - i) % MARKS];
            if best.is_none_or(|b| (m - want).abs() < (b - want).abs()) {
                best = Some(m);
            }
        }
        best
    }

    fn spawn(&mut self, li: usize, v: &[f32; N]) {
        let layer_pitch = match li {
            0 => 0.0,
            1 => v[A_PITCH],
            _ => v[B_PITCH],
        };
        let formant = v[FORMANT] + if li == 0 { 0.0 } else { v[LAYER_FORMANT] };
        let rate = semitones_to_ratio(formant.clamp(-14.0, 14.0));
        let s = self.layers[li].next;
        let want = s - self.delay as f64;

        let voiced = self.tracker.voiced && self.mark_count > 0;
        let mark = if voiced { self.nearest_mark(want) } else { None };
        let period = self.tracker.period.clamp(8.0, self.max_period);
        let aligned = mark.filter(|m| (m - want).abs() < period as f64 * 1.2);

        let (center, half, spacing);
        let mut gain;
        if let Some(m) = aligned {
            let f0 = self.sr / period;
            let lf = f0.log2();
            if li == 0 {
                self.mean_log = if self.mean_log == 0.0 {
                    lf
                } else {
                    self.mean_log + (lf - self.mean_log) * (1.0 / (f0 * 1.2)).min(1.0)
                };
            }
            // Deviations are softly limited to about eight semitones so that exaggerated intonation
            // cannot throw the voice into another register on a single mistracked cycle.
            let dev = (lf - self.mean_log) * v[INTONATION];
            let mut out = self.mean_log + if v[INTONATION] > 1.0 { 0.67 * (dev / 0.67).tanh() } else { dev };
            out += (v[NOTE].max(20.0).log2() - out) * v[MONOTONE];
            out += (v[PITCH] + layer_pitch) / 12.0;
            out += self.wander * v[TREMOR] * 0.11;
            let f = 2f32.powf(out).clamp(24.0, 1600.0);
            let mut ps = self.sr / f;
            ps *= 1.0 + self.rng.bipolar() * v[JITTER] * 0.14;
            let alt = self.layers[li].alternate;
            self.layers[li].alternate = !alt;
            // Vocal fry: every other pulse arrives late and weak, implying a subharmonic.
            ps *= if alt { 1.0 + 0.3 * v[FRY] } else { 1.0 - 0.3 * v[FRY] };
            half = period / rate;
            spacing = ps;
            gain = (ps / half).sqrt().clamp(0.35, 1.7);
            gain *= 1.0 - v[SHIMMER] * 0.7 * self.rng.unit();
            if alt {
                gain *= 1.0 - 0.72 * v[FRY];
            }
            center = m;
        } else {
            // Unvoiced: plain overlap-add at a short fixed period, no pitch change. When formants
            // are shifted the read position is randomised so the grain rate does not turn into a tone.
            half = (0.0052 * self.sr) / rate.max(0.5);
            spacing = half;
            gain = if li == 0 { 1.0 } else { 0.55 };
            let spread = if (rate - 1.0).abs() > 0.02 || li > 0 { half * 0.35 } else { 0.0 };
            center = want + (self.rng.bipolar() * spread) as f64;
        }

        let now = self.t as f64;
        let left = if self.layers[li].prev_half > 0.0 { self.layers[li].prev_half } else { half };
        let layer = &mut self.layers[li];
        if let Some(g) = layer.grains.iter_mut().find(|g| !g.active) {
            *g = Grain { active: true, center, n: (now - s) as f32, left, right: half, rate, gain };
        }
        layer.prev_half = half;
        layer.next = s + spacing.max(16.0) as f64;
    }
}

impl Stage for VoiceStage {
    fn set(&mut self, i: usize, value: f32) {
        if i < N {
            self.p[i].set(value);
            self.wet.set(if self.is_neutral() { 0.0 } else { 1.0 });
        }
    }

    fn latency(&self) -> usize {
        self.delay
    }

    fn reset(&mut self) {
        self.ring.fill(0.0);
        self.tracker.reset();
        self.mark_count = 0;
        self.was_voiced = false;
        let now = self.t as f64;
        self.layers.iter_mut().for_each(|l| l.clear(now));
    }

    fn process(&mut self, buf: &mut [f32]) {
        let mut v = [0.0; N];
        for (o, s) in v.iter_mut().zip(&mut self.p) {
            *o = s.step().1;
        }
        let was_dry = self.wet.value() == 0.0;
        let (w0, w1) = self.wet.step();
        let dw = (w1 - w0) / buf.len().max(1) as f32;
        let mut wet = w0;
        let active = w0 > 0.0 || w1 > 0.0;
        if active && was_dry {
            let now = self.t as f64;
            self.layers.iter_mut().for_each(|l| l.clear(now));
        }

        // Tremor is a slow sine with a random walk on top; a pure LFO sounds mechanical.
        let phase = self.lfo.tick(v[TREMOR_RATE] * buf.len() as f32 / self.sr);
        let target = sin_cycle(phase) * 0.8 + self.rng.bipolar() * 0.9;
        self.wander += (target - self.wander) * 0.12;

        let levels = [1.0, v[A_LEVEL], v[B_LEVEL]];
        let norm = 1.0 / (1.0 + 0.5 * (levels[1] + levels[2]));

        for x in buf.iter_mut() {
            self.ring[self.t as usize & self.mask] = *x;
            self.t += 1;
            if self.tracker.push(*x) {
                self.track_marks();
            } else if self.tracker.voiced && self.t & 31 == 0 {
                self.track_marks();
            }
            let dry = self.at(self.t as i64 - 1 - self.delay as i64);
            if !active {
                *x = dry;
                continue;
            }
            let now = self.t as f64;
            let mut sum = 0.0;
            for li in 0..3 {
                if li > 0 && levels[li] < 1e-4 {
                    // Keep silent layers in step so they start aligned when raised.
                    if self.layers[li].next < now {
                        self.layers[li].next = now;
                    }
                    continue;
                }
                let mut guard = 0;
                while self.layers[li].next - self.lead(li) <= now && guard < 4 {
                    self.spawn(li, &v);
                    guard += 1;
                }
                let mut layer_sum = 0.0;
                for gi in 0..MAX_GRAINS {
                    let g = self.layers[li].grains[gi];
                    if !g.active {
                        continue;
                    }
                    if g.n < g.right {
                        let side = if g.n < 0.0 { g.left } else { g.right };
                        if g.n > -side {
                            // Raised cosine; the two halves may differ so that neighbouring
                            // windows always sum to one at the original pitch.
                            let win = 0.5 + 0.5 * sin_cycle(0.25 + 0.5 * (g.n / side).abs());
                            let s = self.read(g.center + (g.n * g.rate) as f64);
                            layer_sum += s * win * g.gain;
                        }
                        self.layers[li].grains[gi].n = g.n + 1.0;
                    } else {
                        self.layers[li].grains[gi].active = false;
                    }
                }
                sum += layer_sum * levels[li];
            }
            wet += dw;
            *x = dry + (sum * norm - dry) * wet;
        }
    }
}

impl VoiceStage {
    /// How far ahead of its centre a grain has to start.
    #[inline]
    fn lead(&self, li: usize) -> f64 {
        let prev = self.layers[li].prev_half;
        (if prev > 0.0 { prev } else { 0.0052 * self.sr }) as f64
    }
}
