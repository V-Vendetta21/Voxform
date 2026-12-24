//! Time-based effects: chorus, echo and an algorithmic room.

use super::Stage;
use crate::util::*;

fn smooth_all<const N: usize>(init: &[f32], sr: f32, ms: f32) -> [Smooth; N] {
    std::array::from_fn(|i| Smooth::new(init[i], sr, ms))
}

/// One to four modulated delay taps. With one voice and full mix it becomes a vibrato.
pub struct Chorus {
    sr: f32,
    p: [Smooth; 5],
    voices: usize,
    line: DelayLine,
    phase: Phase,
    last: f32,
}

impl Chorus {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        // Order in the spec table: rate, depth, delay, feedback, voices, mix.
        Self {
            sr,
            p: smooth_all(&[init[0], init[1], init[2], init[3], init[5]], sr, 50.0),
            voices: (init[4].round() as usize).clamp(1, 4),
            line: DelayLine::new((sr * 0.06) as usize),
            phase: Phase::default(),
            last: 0.0,
        }
    }
}

impl Stage for Chorus {
    fn set(&mut self, i: usize, v: f32) {
        match i {
            0..=3 => self.p[i].set(v),
            4 => self.voices = (v.round() as usize).clamp(1, 4),
            _ => self.p[4].set(v),
        }
    }
    fn process(&mut self, buf: &mut [f32]) {
        let [rate, depth, delay, fb]: [f32; 4] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[4].step();
        let ms = self.sr * 0.001;
        let n = self.voices;
        let norm = 1.0 / (n as f32).sqrt();
        let inc = rate / self.sr;
        let Self { line, phase, last, .. } = self;
        ramp(buf, mix, |x, m| {
            line.push(*x + *last * fb);
            let ph = phase.tick(inc);
            let mut wet = 0.0;
            for k in 0..n {
                let l = sin_cycle(ph + k as f32 / n as f32);
                let base = delay * (1.0 + 0.23 * k as f32);
                wet += line.read_frac((base + depth * (1.0 + l) * 0.5).max(0.05) * ms);
            }
            *last = wet / n as f32;
            *x += (wet * norm - *x) * m;
        });
    }
    fn reset(&mut self) {
        self.line.reset();
        self.last = 0.0;
    }
}

/// Echo with tone control and tape-style wow.
pub struct Echo {
    sr: f32,
    p: [Smooth; 5],
    line: DelayLine,
    tone: OnePole,
    cut: Biquad,
    lfo: Phase,
    d: f32,
}

impl Echo {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let mut cut = Biquad::identity();
        cut.highpass(sr, 130.0, 0.7);
        Self {
            sr,
            p: smooth_all(init, sr, 60.0),
            line: DelayLine::new((sr * 1.4) as usize),
            tone: OnePole::default(),
            cut,
            lfo: Phase::default(),
            d: init[0] * sr * 0.001,
        }
    }
}

impl Stage for Echo {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        let [time, fb, tone, wow]: [f32; 4] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[4].step();
        self.tone.set_hz(self.sr, tone);
        let l = sin_cycle(self.lfo.tick(0.7 * buf.len() as f32 / self.sr));
        let target = (time + wow * l * 3.0).max(0.5) * self.sr * 0.001;
        let inc = (target - self.d) / buf.len().max(1) as f32;
        let fb = fb.clamp(0.0, 0.92);
        let Self { line, tone, cut, d, .. } = self;
        ramp(buf, mix, |x, m| {
            *d += inc;
            let y = cut.tick(tone.tick(line.read_frac(*d)));
            line.push(*x + y * fb);
            *x += y * m;
        });
    }
    fn reset(&mut self) {
        self.line.reset();
        self.tone.reset();
        self.cut.reset();
    }
}

const LINES: usize = 8;
/// Mutually prime-ish lengths in milliseconds at size 1.
const LENGTHS: [f32; LINES] = [41.3, 47.9, 53.7, 61.1, 67.3, 73.9, 83.3, 97.1];
const DIFFUSERS: [f32; 4] = [4.77, 3.59, 12.73, 9.31];
const EARLY: [(f32, f32); 6] = [(4.3, 0.84), (9.7, -0.62), (15.1, 0.55), (22.9, 0.43), (31.7, -0.36), (43.3, 0.29)];

/// Eight-line feedback delay network with input diffusion and separate early reflections.
pub struct Reverb {
    sr: f32,
    p: [Smooth; 8],
    pre: DelayLine,
    cut: Biquad,
    ap: [DelayLine; 4],
    lines: [DelayLine; LINES],
    damp: [OnePole; LINES],
    lfo: Phase,
    size_now: f32,
}

impl Reverb {
    pub fn new(sr: f32, init: &[f32]) -> Self {
        let ms = sr * 0.001;
        Self {
            sr,
            p: smooth_all(init, sr, 60.0),
            pre: DelayLine::new((ms * 220.0) as usize),
            cut: Biquad::identity(),
            ap: std::array::from_fn(|i| DelayLine::new((DIFFUSERS[i] * ms * 2.0) as usize)),
            lines: std::array::from_fn(|i| DelayLine::new((LENGTHS[i] * ms * 1.7) as usize)),
            damp: [OnePole::default(); LINES],
            lfo: Phase::default(),
            size_now: init[0],
        }
    }
}

impl Stage for Reverb {
    fn set(&mut self, i: usize, v: f32) {
        self.p[i].set(v);
    }
    fn process(&mut self, buf: &mut [f32]) {
        // size, decay, damp, predelay, lowcut, motion, early, mix
        let v: [f32; 7] = std::array::from_fn(|i| self.p[i].step().1);
        let mix = self.p[7].step();
        let ms = self.sr * 0.001;
        // Large size jumps would sweep the delay lines audibly, so move at a limited speed.
        self.size_now += (v[0] - self.size_now).clamp(-0.004, 0.004);
        let size = 0.12 + self.size_now * 1.45;
        self.cut.highpass(self.sr, v[4], 0.7);
        for d in &mut self.damp {
            d.set_hz(self.sr, v[2]);
        }
        let len: [f32; LINES] = std::array::from_fn(|i| LENGTHS[i] * size * ms);
        // Per-line gain for the requested RT60.
        let g: [f32; LINES] = std::array::from_fn(|i| 10f32.powf(-3.0 * len[i] / (v[1].max(0.05) * self.sr)).min(0.985));
        let inc = 0.61 / self.sr;
        let depth = v[5] * 0.45 * ms;
        let predelay = v[3] * ms;
        let early_scale = 0.35 + size;
        let early = v[6];
        let Self { pre, cut, ap, lines, damp, lfo, .. } = self;
        ramp(buf, mix, |x, m| {
            pre.push(cut.tick(*x));
            let input = pre.read_frac(predelay);
            let mut er = 0.0;
            for (t, a) in EARLY {
                er += a * pre.read_frac((predelay + t * early_scale * ms).min(215.0 * ms));
            }
            let mut d = input;
            for (k, line) in ap.iter_mut().enumerate() {
                let z = line.read((DIFFUSERS[k] * ms) as usize);
                let y = z - 0.62 * d;
                line.push(d + 0.62 * y);
                d = y;
            }
            let ph = lfo.tick(inc);
            let mut out = [0.0f32; LINES];
            let mut sum = 0.0;
            for k in 0..LINES {
                let mo = if depth > 0.0 { depth * (1.0 + sin_cycle(ph + k as f32 * 0.125)) } else { 0.0 };
                out[k] = damp[k].tick(lines[k].read_frac(len[k] + mo)) * g[k];
                sum += out[k];
            }
            // Householder feedback: lossless mixing with one addition per line.
            let s = sum * (2.0 / LINES as f32);
            let mut wet = 0.0;
            for k in 0..LINES {
                lines[k].push(d * 0.5 + out[k] - s);
                wet += if k & 1 == 0 { out[k] } else { -out[k] };
            }
            let wet = wet * 0.62 * (1.0 - early * 0.6) + er * early;
            // Dry stays at full level until mix passes half way, then fades.
            let dry = (2.0 - 2.0 * m).min(1.0);
            *x = *x * dry + wet * (2.0 * m).min(1.0) * 0.9;
        });
    }
    fn reset(&mut self) {
        self.pre.reset();
        self.cut.reset();
        self.ap.iter_mut().for_each(DelayLine::reset);
        self.lines.iter_mut().for_each(DelayLine::reset);
        self.damp.iter_mut().for_each(OnePole::reset);
    }
}
