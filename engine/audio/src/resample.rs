//! Band-limited resampling with a continuously adjustable ratio.
//!
//! A microphone and a virtual cable run from different clocks. Even at "48 kHz" on both sides one
//! of them is a few dozen parts per million faster, so a plain ring buffer between them slowly
//! fills up or runs dry. [`MicReader`] watches the fill level and bends the resampling ratio by a
//! fraction of a percent to hold it steady, which is inaudible.

use rtrb::Consumer;

const PHASES: usize = 256;

/// Windowed-sinc interpolator that pulls input samples as it needs them.
pub struct Resampler {
    taps: usize,
    table: Vec<f32>,
    /// Two copies back to back so that a window is always contiguous.
    hist: Vec<f32>,
    at: usize,
    frac: f64,
}

impl Resampler {
    /// `ratio` is input rate / output rate.
    pub fn new(ratio: f64) -> Self {
        // When reducing the rate, lower the cutoff and lengthen the filter to match.
        let scale = ratio.max(1.0);
        let taps = ((24.0 * scale).ceil() as usize).next_multiple_of(4).min(160);
        let cutoff = 0.94 / scale;
        let mut table = vec![0.0f32; (PHASES + 1) * taps];
        for ph in 0..=PHASES {
            let frac = ph as f64 / PHASES as f64;
            let mut sum = 0.0;
            for k in 0..taps {
                let x = k as f64 - (taps as f64 / 2.0 - 1.0) - frac;
                let sinc = if x.abs() < 1e-9 { cutoff } else { (std::f64::consts::PI * x * cutoff).sin() / (std::f64::consts::PI * x) };
                let u = (x / (taps as f64 / 2.0)).clamp(-1.0, 1.0);
                let win = 0.42 + 0.5 * (std::f64::consts::PI * u).cos() + 0.08 * (2.0 * std::f64::consts::PI * u).cos();
                let c = sinc * win;
                table[ph * taps + k] = c as f32;
                sum += c;
            }
            table[ph * taps..(ph + 1) * taps].iter_mut().for_each(|c| *c /= sum as f32);
        }
        Self { taps, table, hist: vec![0.0; taps * 2], at: 0, frac: 0.0 }
    }

    /// Delay in input samples.
    pub fn delay(&self) -> usize {
        self.taps / 2
    }

    #[inline]
    fn push(&mut self, x: f32) {
        self.hist[self.at] = x;
        self.hist[self.at + self.taps] = x;
        self.at += 1;
        if self.at == self.taps {
            self.at = 0;
        }
    }

    /// Produces one output sample, advancing the input by `ratio` samples.
    #[inline]
    pub fn next(&mut self, ratio: f64, mut pull: impl FnMut() -> f32) -> f32 {
        self.frac += ratio;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            let x = pull();
            self.push(x);
        }
        let pos = self.frac * PHASES as f64;
        let ph = pos as usize;
        let t = (pos - ph as f64) as f32;
        let w = &self.hist[self.at..self.at + self.taps];
        let a = &self.table[ph * self.taps..(ph + 1) * self.taps];
        let b = &self.table[(ph + 1) * self.taps..(ph + 2).min(PHASES + 1) * self.taps];
        let b = if b.is_empty() { a } else { b };
        let (mut ya, mut yb) = (0.0, 0.0);
        for ((x, a), b) in w.iter().zip(a).zip(b) {
            ya += x * a;
            yb += x * b;
        }
        ya + (yb - ya) * t
    }

    /// One-off conversion for files.
    pub fn convert(input: &[f32], from: u32, to: u32) -> Vec<f32> {
        if from == to {
            return input.to_vec();
        }
        let ratio = from as f64 / to as f64;
        let mut r = Self::new(ratio);
        let n = (input.len() as f64 / ratio) as usize;
        let mut it = input.iter().copied();
        for _ in 0..r.delay() {
            let x = it.next().unwrap_or(0.0);
            r.push(x);
        }
        (0..n).map(|_| r.next(ratio, || it.next().unwrap_or(0.0))).collect()
    }
}

/// What the writing side tells the reading side about its rhythm.
#[derive(Clone, Copy, Debug)]
pub struct Feed {
    /// Samples per write.
    pub period: f64,
    /// Seconds since the last write.
    pub age: f64,
}

/// Reads one clock domain from another through a ring buffer.
///
/// Both sides work in bursts, so the raw fill level jumps by a whole burst whenever the order of
/// two nearly simultaneous callbacks flips. Adding the audio that must have been captured since
/// the last write (`age`) gives a level that only moves with real clock drift.
pub struct ClockBridge {
    ring: Consumer<f32>,
    rs: Resampler,
    nominal: f64,
    rate: f64,
    /// Safety reserve in samples on top of what the burst sizes require.
    margin: f64,
    max_margin: f64,
    level: f64,
    ratio: f64,
    primed: bool,
    /// Starts and ends of gaps are faded; a hard edge would click.
    gain: f32,
    last: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BridgeReport {
    pub underrun: bool,
    pub skipped: bool,
}

impl ClockBridge {
    /// `in_rate`/`out_rate` in Hz, `margin` in seconds.
    pub fn new(ring: Consumer<f32>, in_rate: f64, out_rate: f64, margin: f64) -> Self {
        let nominal = in_rate / out_rate;
        Self {
            ring,
            rs: Resampler::new(nominal),
            nominal,
            rate: in_rate,
            margin: margin * in_rate,
            max_margin: in_rate * 0.06,
            level: 0.0,
            ratio: nominal,
            primed: false,
            gain: 0.0,
            last: 0.0,
        }
    }

    /// Average buffered time including the interpolator, in milliseconds.
    pub fn delay_ms(&self) -> f32 {
        ((self.level + self.rs.delay() as f64) / self.rate * 1000.0) as f32
    }

    /// Called once per device callback, before the reads belonging to it.
    pub fn begin(&mut self, frames_out: usize, feed: Feed) -> BridgeReport {
        let mut rep = BridgeReport::default();
        let have = self.ring.slots() as f64;
        let need = frames_out as f64 * self.nominal + 2.0;
        let period = feed.period.clamp(1.0, self.rate * 0.1);
        let level = have + (feed.age * self.rate).clamp(0.0, period * 1.5);
        let target = need + period + self.margin;
        if !self.primed {
            if have >= need + self.margin && level >= target {
                // Drop any backlog that built up while waiting so that latency starts at the target.
                self.discard((level - target) as usize);
                self.level = target;
                self.ratio = self.nominal;
                self.primed = true;
            }
            return rep;
        }
        if have < need {
            // Out of data: fall silent, wait for the buffer to refill, and keep more in reserve.
            self.primed = false;
            self.margin = (self.margin * 1.4 + self.rate * 0.001).min(self.max_margin);
            rep.underrun = true;
            return rep;
        }
        if level > target + period + self.rate * 0.02 {
            self.discard((level - target) as usize);
            self.level = target;
            self.gain = 0.0;
            rep.skipped = true;
        }
        self.level += (level - self.level) * 0.03;
        let error = (self.level - target) / self.rate;
        self.ratio = self.nominal * (1.0 + (error * 0.8).clamp(-0.004, 0.004));
        rep
    }

    fn discard(&mut self, n: usize) {
        if let Ok(c) = self.ring.read_chunk(n.min(self.ring.slots())) {
            c.commit_all();
        }
    }

    #[inline]
    pub fn sample(&mut self) -> f32 {
        if self.primed {
            let ring = &mut self.ring;
            let last = &mut self.last;
            let y = self.rs.next(self.ratio, || {
                // The begin() check makes this practically always succeed; repeating the last
                // sample is the gentlest thing to do in the remaining corner cases.
                *last = ring.pop().unwrap_or(*last * 0.98);
                *last
            });
            self.gain = (self.gain + 0.004).min(1.0);
            y * self.gain
        } else {
            self.gain = (self.gain - 0.01).max(0.0);
            if self.gain == 0.0 {
                return 0.0;
            }
            self.last *= 0.98;
            self.last * self.gain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtrb::RingBuffer;

    fn tone(hz: f64, sr: f64, n: usize) -> Vec<f32> {
        (0..n).map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / sr).sin() as f32).collect()
    }
    /// Residual after removing the best-fitting sine, in dB.
    fn residual(y: &[f32], hz: f64, sr: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (i, v) in y.iter().enumerate() {
            let p = 2.0 * std::f64::consts::PI * hz * i as f64 / sr;
            s += *v as f64 * p.sin();
            c += *v as f64 * p.cos();
        }
        let n = y.len() as f64;
        let (s, c) = (2.0 * s / n, 2.0 * c / n);
        let e: f64 = y
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let p = 2.0 * std::f64::consts::PI * hz * i as f64 / sr;
                (*v as f64 - s * p.sin() - c * p.cos()).powi(2)
            })
            .sum::<f64>()
            / n;
        10.0 * (e / 0.5).max(1e-20).log10()
    }

    #[test]
    fn converts_common_rates_cleanly() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000), (16_000, 48_000), (8_000, 48_000)] {
            let y = Resampler::convert(&tone(1000.0, from as f64, from as usize), from, to);
            let mid = &y[y.len() / 4..y.len() / 2];
            // Whole number of periods for the fit.
            let per = to as usize / 1000 * 1000 / 1000;
            let mid = &mid[..mid.len() / (to as usize / 100) * (to as usize / 100)];
            let r = residual(mid, 1000.0, to as f64);
            assert!(per > 0 && r < -60.0, "{from} -> {to}: distortion at {r:.1} dB");
        }
    }

    /// Runs both sides on simulated clocks. Returns interruptions and the range of delays.
    fn simulate(ppm: f64, in_period: usize, out_period: usize, jitter: f64, seconds: f64) -> (usize, f32, f32) {
        let sr = 48_000.0;
        let (mut tx, rx) = RingBuffer::new(9600);
        let mut b = ClockBridge::new(rx, sr, sr, 0.004);
        let mut rng = voxform_dsp::util::Rng::new(7);
        let in_step = in_period as f64 / (sr * (1.0 + ppm * 1e-6));
        let out_step = out_period as f64 / sr;
        let (mut wrote, mut fired_at) = (0u64, 0.0);
        let (mut bad, mut lo, mut hi) = (0, f32::MAX, 0.0f32);
        for k in 1..(seconds / out_step) as u64 {
            let now = k as f64 * out_step + rng.bipolar().abs() as f64 * jitter;
            while (wrote + 1) as f64 * in_step <= now {
                wrote += 1;
                fired_at = wrote as f64 * in_step;
                for _ in 0..in_period {
                    let _ = tx.push(0.1);
                }
            }
            let r = b.begin(out_period, Feed { period: in_period as f64, age: now - fired_at });
            let settled = now > 2.0;
            bad += (settled && (r.underrun || r.skipped)) as usize;
            for _ in 0..out_period {
                b.sample();
            }
            if settled {
                lo = lo.min(b.delay_ms());
                hi = hi.max(b.delay_ms());
            }
        }
        (bad, lo, hi)
    }

    #[test]
    fn follows_a_drifting_clock_without_gaps() {
        for (ppm, i, o) in
            [(300.0, 480, 480), (-300.0, 480, 480), (50.0, 441, 480), (-120.0, 1024, 480), (80.0, 480, 1024), (0.0, 128, 960)]
        {
            let (bad, lo, hi) = simulate(ppm, i, o, 0.0015, 90.0);
            assert_eq!(bad, 0, "{ppm} ppm, {i} in, {o} out: {bad} interruptions");
            let ideal = (i + o) as f32 / 48.0 + 4.3;
            assert!(hi < ideal + 2.5 && hi - lo < 4.0, "{ppm} ppm, {i} in, {o} out: {lo:.1} to {hi:.1} ms, expected {ideal:.1}");
        }
    }

    #[test]
    fn recovers_after_the_source_stops() {
        let (mut tx, rx) = RingBuffer::new(9600);
        let mut b = ClockBridge::new(rx, 48_000.0, 48_000.0, 0.002);
        let mut run = |b: &mut ClockBridge, feed: bool, n: usize| {
            let (mut last, mut under, mut age) = (0.0, 0, 0.0);
            for _ in 0..n {
                if feed {
                    for _ in 0..480 {
                        let _ = tx.push(0.5);
                    }
                } else {
                    age += 0.01;
                }
                under += b.begin(480, Feed { period: 480.0, age }).underrun as usize;
                for _ in 0..480 {
                    last = b.sample();
                }
            }
            (last, under)
        };
        assert!((run(&mut b, true, 20).0 - 0.5).abs() < 0.01);
        let (v, u) = run(&mut b, false, 20);
        assert_eq!((v, u), (0.0, 1), "silent after one reported underrun");
        assert!((run(&mut b, true, 20).0 - 0.5).abs() < 0.01);
    }
}
