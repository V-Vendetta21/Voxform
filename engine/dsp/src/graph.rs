//! The complete live signal path.
//!
//! ```text
//! mic ─ trim ─ low cut ─ noise suppression ─ gate ─┬─ voice ─ soundspace ─ EQ ─ comp ─┬─ mute ─ limiter ─► route
//!        │                       sounds "through" ─┘                sounds "direct" ─┤
//!        └──────────────────────────── bypass ─────────────────────────────────────┘└─ level ─ limiter ─► monitor
//! ```
//!
//! [`LiveGraph::process`] and [`LiveGraph::apply`] run on the audio callback. Everything that
//! needs memory (chains, clips) is built elsewhere and handed over by pointer; finished objects
//! come back through [`LiveGraph::take_garbage`] so they can be freed elsewhere too.

use crate::chain::{Chain, Slot};
use crate::limiter::Limiter;
use crate::stages::{tone, Stage};
use crate::util::*;
use std::sync::Arc;

pub const MAX_SOUNDS: usize = 16;

/// Microphone clean-up, independent of the selected voice.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Cleanup {
    pub low_cut: bool,
    pub low_cut_hz: f32,
    /// 0 = off, 1 = full suppression.
    pub denoise: f32,
    pub gate: bool,
    pub gate_db: f32,
    pub eq_low: f32,
    pub eq_mid: f32,
    pub eq_high: f32,
    /// 0 = off, 1 = firm levelling.
    pub compress: f32,
    /// One-switch setting for calls: presence lift and gentle levelling on top of the above.
    pub clarity: bool,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            low_cut: true,
            low_cut_hz: 80.0,
            denoise: 0.0,
            gate: false,
            gate_db: -48.0,
            eq_low: 0.0,
            eq_mid: 0.0,
            eq_high: 0.0,
            compress: 0.0,
            clarity: false,
        }
    }
}

impl Cleanup {
    /// Brings values from disk or IPC into their valid ranges.
    pub fn sanitized(mut self) -> Self {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.low_cut_hz = fix(self.low_cut_hz, 40.0, 300.0, 80.0);
        self.denoise = fix(self.denoise, 0.0, 1.0, 0.0);
        self.gate_db = fix(self.gate_db, -80.0, -10.0, -48.0);
        self.eq_low = fix(self.eq_low, -12.0, 12.0, 0.0);
        self.eq_mid = fix(self.eq_mid, -12.0, 12.0, 0.0);
        self.eq_high = fix(self.eq_high, -12.0, 12.0, 0.0);
        self.compress = fix(self.compress, 0.0, 1.0, 0.0);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SoundRoute {
    /// Mixed in front of the voice chain, so it is transformed too.
    Voice,
    #[default]
    Direct,
    /// Only the user hears it.
    Monitor,
}

/// A decoded clip at the engine rate, ready to play.
pub struct Play {
    pub id: u32,
    pub data: Arc<Vec<f32>>,
    pub start: usize,
    pub end: usize,
    pub gain: f32,
    pub route: SoundRoute,
}

struct Voice {
    play: Play,
    pos: usize,
    stopping: bool,
    fade: f32,
}

pub enum Command {
    Voice(Box<Chain>),
    Space(Box<Chain>),
    VoiceParam {
        stage: u8,
        param: u8,
        value: f32,
    },
    SpaceParam {
        stage: u8,
        param: u8,
        value: f32,
    },
    VoiceGain(f32),
    SpaceGain(f32),
    Trim(f32),
    Output(f32),
    Bypass(bool),
    Mute(bool),
    Monitor(f32),
    SoundLevel(f32),
    Cleanup(Cleanup),
    Play(Box<Play>),
    StopSound(u32),
    StopAllSounds,
    /// Emits the quiet two-tone signal used to verify the virtual route.
    Probe(bool),
    ClearFault,
}

pub enum Garbage {
    Chain(#[allow(dead_code)] Box<Chain>),
    Play(#[allow(dead_code)] Box<Play>),
    Clip(#[allow(dead_code)] Arc<Vec<f32>>),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Meters {
    pub input_peak: f32,
    pub input_rms: f32,
    pub output_peak: f32,
    pub output_rms: f32,
    /// Lowest limiter gain since the last read.
    pub limiter: f32,
    pub gate_open: bool,
    pub fault: bool,
    /// Bit mask of slots with a playing sound.
    pub sounds: u32,
}

/// Probe frequencies: away from speech harmonics' strongest region and from mains hum multiples.
pub const PROBE_HZ: [f32; 2] = [1733.0, 2741.0];

#[cfg(feature = "denoise")]
struct Denoise {
    state: Box<nnnoiseless::DenoiseState<'static>>,
    input: [f32; 480],
    output: [f32; 480],
    n: usize,
}

#[cfg(feature = "denoise")]
impl Denoise {
    fn new() -> Self {
        let mut state = nnnoiseless::DenoiseState::new();
        // The crate builds its FFT tables on first use. Do that here, not on the audio thread.
        state.process_frame(&mut [0.0; 480], &[0.0; 480]);
        Self { state, input: [0.0; 480], output: [0.0; 480], n: 0 }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        // RNNoise works on 10 ms frames in 16-bit range.
        let y = self.output[self.n];
        self.input[self.n] = x * 32768.0;
        self.n += 1;
        if self.n == 480 {
            self.n = 0;
            self.state.process_frame(&mut self.output, &self.input);
            for v in &mut self.output {
                *v /= 32768.0;
            }
        }
        y
    }
}

pub struct LiveGraph {
    sr: f32,
    trim: Smooth,
    output: Smooth,
    bypass: Smooth,
    mute: Smooth,
    monitor: Smooth,
    sound_level: Smooth,
    cleanup: Cleanup,
    low_cut: [Biquad; 2],
    low_cut_mix: Smooth,
    #[cfg(feature = "denoise")]
    denoise: Denoise,
    denoise_mix: Smooth,
    gate: tone::Gate,
    voice: Slot,
    space: Slot,
    eq: tone::Eq,
    comp: tone::Compressor,
    limiter: Limiter,
    monitor_limiter: Limiter,
    sounds: [Option<Voice>; MAX_SOUNDS],
    garbage: [Option<Garbage>; 32],
    probe: Smooth,
    probe_phase: [Phase; 2],
    user_bypass: bool,
    fault: bool,
    meters: Meters,
}

impl LiveGraph {
    /// `sr` should be 48 kHz when noise suppression is used; the model is trained for that rate.
    pub fn new(sr: f32) -> Self {
        let fast = |v: f32| Smooth::new(v, sr, 4.0);
        let mut g = Self {
            sr,
            trim: Smooth::new(1.0, sr, 20.0),
            output: Smooth::new(1.0, sr, 20.0),
            bypass: fast(0.0),
            mute: fast(1.0),
            monitor: Smooth::new(0.0, sr, 20.0),
            sound_level: Smooth::new(1.0, sr, 20.0),
            cleanup: Cleanup::default(),
            low_cut: [Biquad::identity(); 2],
            low_cut_mix: Smooth::new(1.0, sr, 20.0),
            #[cfg(feature = "denoise")]
            denoise: Denoise::new(),
            denoise_mix: Smooth::new(0.0, sr, 25.0),
            gate: tone::Gate::new(sr, &[-48.0, 0.0, 180.0, 140.0]),
            voice: Slot::new(sr),
            space: Slot::new(sr),
            eq: tone::Eq::new(sr, &[180.0, 0.0, 2600.0, 0.0, 0.8, 7000.0, 0.0]),
            comp: tone::Compressor::new(sr, &[-20.0, 1.0, 8.0, 160.0, 0.0, 0.0]),
            limiter: Limiter::new(sr, -1.0),
            monitor_limiter: Limiter::new(sr, -3.0),
            sounds: Default::default(),
            garbage: Default::default(),
            probe: Smooth::new(0.0, sr, 10.0),
            probe_phase: [Phase::default(); 2],
            user_bypass: false,
            fault: false,
            meters: Meters { limiter: 1.0, ..Default::default() },
        };
        g.set_cleanup(Cleanup::default());
        g
    }

    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    fn set_cleanup(&mut self, c: Cleanup) {
        let c = c.sanitized();
        self.low_cut[0].highpass(self.sr, c.low_cut_hz, 0.541);
        self.low_cut[1].highpass(self.sr, c.low_cut_hz, 1.307);
        self.low_cut_mix.set(if c.low_cut { 1.0 } else { 0.0 });
        self.denoise_mix.set(c.denoise);
        self.gate.set(0, c.gate_db);
        self.gate.set(1, if c.gate { 36.0 } else { 0.0 });
        let lift = if c.clarity { 1.0 } else { 0.0 };
        self.eq.set(1, (c.eq_low - 2.0 * lift).max(-18.0));
        self.eq.set(3, c.eq_mid + 3.0 * lift);
        self.eq.set(6, c.eq_high + 1.5 * lift);
        let amount = c.compress.max(0.45 * lift);
        self.comp.set(0, -18.0 - 12.0 * amount);
        self.comp.set(1, 1.0 + 4.0 * amount);
        self.comp.set(4, 7.0 * amount);
        self.comp.set(5, if amount > 0.0 { 1.0 } else { 0.0 });
        self.cleanup = c;
    }

    fn trash(&mut self, g: Garbage) {
        if let Some(free) = self.garbage.iter_mut().find(|x| x.is_none()) {
            *free = Some(g);
        }
    }

    pub fn take_garbage(&mut self) -> Option<Garbage> {
        if let Some(c) = self.voice.take_retired().or_else(|| self.space.take_retired()) {
            return Some(Garbage::Chain(c));
        }
        self.garbage.iter_mut().find_map(|g| g.take())
    }

    pub fn apply(&mut self, cmd: Command) {
        match cmd {
            Command::Voice(c) => self.voice.swap(c),
            Command::Space(c) => self.space.swap(c),
            Command::VoiceParam { stage, param, value } => self.voice.target().set(stage as usize, param as usize, value),
            Command::SpaceParam { stage, param, value } => self.space.target().set(stage as usize, param as usize, value),
            Command::VoiceGain(db) => self.voice.target().set_gain_db(db),
            Command::SpaceGain(db) => self.space.target().set_gain_db(db),
            Command::Trim(db) => self.trim.set(db_to_gain(db.clamp(-24.0, 24.0))),
            Command::Output(db) => self.output.set(if db <= -59.0 { 0.0 } else { db_to_gain(db.min(12.0)) }),
            Command::Bypass(b) => {
                self.user_bypass = b;
                self.bypass.set(if b || self.fault { 1.0 } else { 0.0 });
            }
            Command::Mute(m) => self.mute.set(if m { 0.0 } else { 1.0 }),
            Command::Monitor(g) => self.monitor.set(g.clamp(0.0, 1.5)),
            Command::SoundLevel(g) => self.sound_level.set(g.clamp(0.0, 1.5)),
            Command::Cleanup(c) => self.set_cleanup(c),
            Command::Play(mut p) => {
                p.end = p.end.min(p.data.len());
                if p.start >= p.end {
                    self.trash(Garbage::Play(p));
                    return;
                }
                let slot = self.sounds.iter().position(|s| s.is_none());
                match slot {
                    Some(i) => {
                        // Moves the contents out; the empty box itself is returned for freeing.
                        let play = Play { data: p.data.clone(), ..*p };
                        self.sounds[i] = Some(Voice { pos: play.start, play, stopping: false, fade: 0.0 });
                        self.trash(Garbage::Play(p));
                    }
                    None => self.trash(Garbage::Play(p)),
                }
            }
            Command::StopSound(id) => self.sounds.iter_mut().flatten().filter(|v| v.play.id == id).for_each(|v| v.stopping = true),
            Command::StopAllSounds => self.sounds.iter_mut().flatten().for_each(|v| v.stopping = true),
            Command::Probe(on) => self.probe.set(if on { 0.045 } else { 0.0 }),
            Command::ClearFault => {
                self.fault = false;
                self.bypass.set(if self.user_bypass { 1.0 } else { 0.0 });
            }
        }
    }

    /// Delay added by processing, in samples, excluding device buffers.
    pub fn latency(&self) -> usize {
        let fx = if self.bypass.target() > 0.5 { 0 } else { self.voice.latency() + self.space.latency() };
        let dn = if cfg!(feature = "denoise") && self.denoise_mix.target() > 0.0 && self.bypass.target() < 0.5 { 960 } else { 0 };
        fx + dn + self.limiter.latency()
    }

    /// Reads and clears the peak meters.
    pub fn take_meters(&mut self) -> Meters {
        let mut m = std::mem::replace(&mut self.meters, Meters { limiter: 1.0, ..Default::default() });
        m.limiter = m.limiter.min(self.limiter.take_min_gain());
        m.gate_open = self.gate.is_open();
        m.fault = self.fault;
        m.sounds = self.sounds.iter().enumerate().fold(0, |a, (i, s)| a | (s.is_some() as u32) << i);
        m
    }

    /// Ids of sounds that are currently audible.
    pub fn playing(&self) -> [u32; MAX_SOUNDS] {
        std::array::from_fn(|i| self.sounds[i].as_ref().map_or(0, |v| v.play.id))
    }

    /// Switches to the dry signal after a stage misbehaved. The route itself keeps running.
    pub fn trip(&mut self) {
        self.fault = true;
        self.bypass.set(1.0);
        self.bypass.snap();
        self.voice.reset();
        self.space.reset();
    }

    fn mix_sounds(&mut self, through: &mut [f32], direct: &mut [f32], monitor: &mut [f32]) {
        let level = self.sound_level.step().1;
        let fade = 1.0 / (0.004 * self.sr);
        for i in 0..MAX_SOUNDS {
            let Some(v) = self.sounds[i].as_mut() else { continue };
            let out: &mut [f32] = match v.play.route {
                SoundRoute::Voice => &mut *through,
                SoundRoute::Direct => &mut *direct,
                SoundRoute::Monitor => &mut *monitor,
            };
            let g = v.play.gain * level;
            let mut done = false;
            for o in out.iter_mut() {
                let near_end = v.play.end - v.pos <= (0.004 * self.sr) as usize;
                v.fade = if v.stopping || near_end { v.fade - fade } else { (v.fade + fade).min(1.0) };
                if v.pos >= v.play.end || ((v.stopping || near_end) && v.fade <= 0.0) {
                    done = true;
                    break;
                }
                *o += v.play.data[v.pos] * g * v.fade;
                v.pos += 1;
            }
            if done || v.pos >= v.play.end {
                if let Some(v) = self.sounds[i].take() {
                    self.trash(Garbage::Clip(v.play.data));
                }
            }
        }
    }

    /// Processes mono audio. All three slices must have the same length; any length is accepted.
    pub fn process(&mut self, input: &[f32], route: &mut [f32], monitor: &mut [f32]) {
        let n = input.len().min(route.len()).min(monitor.len());
        let mut i = 0;
        while i < n {
            let e = (i + MAX_BLOCK).min(n);
            self.block(&input[i..e], &mut route[i..e], &mut monitor[i..e]);
            i = e;
        }
    }

    fn block(&mut self, input: &[f32], route: &mut [f32], monitor: &mut [f32]) {
        let n = input.len();
        let mut dry = [0.0f32; MAX_BLOCK];
        let mut wet = [0.0f32; MAX_BLOCK];
        let mut direct = [0.0f32; MAX_BLOCK];
        let mut private = [0.0f32; MAX_BLOCK];
        for (d, x) in dry.iter_mut().zip(input) {
            *d = if x.is_finite() { x.clamp(-4.0, 4.0) } else { 0.0 };
        }
        ramp(&mut dry[..n], self.trim.step(), |x, g| *x *= g);
        for x in &dry[..n] {
            self.meters.input_peak = self.meters.input_peak.max(x.abs());
            self.meters.input_rms += (x * x - self.meters.input_rms) * 0.0006;
        }

        // Clean-up. The low cut also removes DC, which would otherwise skew the drive stages.
        wet[..n].copy_from_slice(&dry[..n]);
        let lc = &mut self.low_cut;
        ramp(&mut wet[..n], self.low_cut_mix.step(), |x, m| {
            let y = tick2(lc, *x);
            *x += (y - *x) * m;
        });
        let dn = self.denoise_mix.step();
        #[cfg(feature = "denoise")]
        if dn.0 > 0.0 || dn.1 > 0.0 {
            let d = &mut self.denoise;
            ramp(&mut wet[..n], dn, |x, m| {
                let y = d.tick(*x);
                *x += (y - *x) * m;
            });
        }
        #[cfg(not(feature = "denoise"))]
        let _ = dn;
        self.gate.process(&mut wet[..n]);

        self.mix_sounds(&mut wet[..n], &mut direct[..n], &mut private[..n]);

        let byp = self.bypass.step();
        // Keep running the chains while bypassed so that un-bypassing is instant, except after a
        // fault, when they must not be touched again until cleared.
        if !self.fault {
            self.voice.process(&mut wet[..n]);
            self.space.process(&mut wet[..n]);
            self.eq.process(&mut wet[..n]);
            self.comp.process(&mut wet[..n]);
            if !wet[..n].iter().fold(0.0f32, |a, x| a + x.abs()).is_finite() {
                self.trip();
                wet[..n].copy_from_slice(&dry[..n]);
            }
        } else {
            wet[..n].copy_from_slice(&dry[..n]);
        }

        let inc = (byp.1 - byp.0) / n as f32;
        let mut b = byp.0;
        for k in 0..n {
            b += inc;
            route[k] = wet[k] + (dry[k] - wet[k]) * b + direct[k];
        }
        ramp(&mut route[..n], self.output.step(), |x, g| *x *= g);

        let mon = self.monitor.step();
        monitor[..n].copy_from_slice(&route[..n]);
        for (m, p) in monitor.iter_mut().zip(&private) {
            *m += p;
        }
        ramp(&mut monitor[..n], mon, |x, g| *x *= g);
        self.monitor_limiter.process(&mut monitor[..n]);

        ramp(&mut route[..n], self.mute.step(), |x, g| *x *= g);
        let pr = self.probe.step();
        if pr.0 > 0.0 || pr.1 > 0.0 {
            let ph = &mut self.probe_phase;
            let sr = self.sr;
            ramp(&mut route[..n], pr, |x, g| {
                *x += g * (sin_cycle(ph[0].tick(PROBE_HZ[0] / sr)) + sin_cycle(ph[1].tick(PROBE_HZ[1] / sr)));
            });
        }
        self.limiter.process(&mut route[..n]);
        for x in &route[..n] {
            self.meters.output_peak = self.meters.output_peak.max(x.abs());
            self.meters.output_rms += (x * x - self.meters.output_rms) * 0.0006;
        }
    }
}
