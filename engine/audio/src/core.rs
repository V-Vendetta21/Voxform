//! The part that runs inside an output device's callback.

use crate::{
    resample::{BridgeReport, ClockBridge, Feed, Resampler},
    ENGINE_RATE,
};
use rtrb::{Consumer, Producer};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::Instant,
};
use voxform_dsp::{graph::MAX_SOUNDS, util::MAX_BLOCK, Command, Garbage, LiveGraph};

/// Rhythm of one writer, readable from another thread.
#[derive(Default)]
pub struct FeedClock {
    period: AtomicU32,
    last_us: AtomicU64,
    ticks: AtomicU64,
}

impl FeedClock {
    #[inline]
    pub fn wrote(&self, epoch: Instant, samples: usize) {
        // Follow the largest recent burst; forget a one-off large one within a second or two.
        let old = self.period.load(Relaxed);
        let decayed = old - (old / 256).min(old);
        self.period.store((samples as u32).max(decayed), Relaxed);
        self.last_us.store(epoch.elapsed().as_micros() as u64, Relaxed);
        self.ticks.fetch_add(1, Relaxed);
    }
    #[inline]
    fn read(&self, epoch: Instant) -> Feed {
        let now = epoch.elapsed().as_micros() as u64;
        Feed {
            period: self.period.load(Relaxed) as f64,
            age: now.saturating_sub(self.last_us.load(Relaxed)) as f64 * 1e-6,
        }
    }
    pub fn ticks(&self) -> u64 {
        self.ticks.load(Relaxed)
    }
    pub fn reset(&self) {
        self.period.store(0, Relaxed);
    }
}

/// An `f32` peak that one thread raises and another reads and clears. Works because the bit
/// patterns of non-negative floats sort like the numbers.
#[derive(Default)]
pub struct Peak(AtomicU32);
impl Peak {
    #[inline]
    pub fn raise(&self, v: f32) {
        self.0.fetch_max(v.max(0.0).to_bits(), Relaxed);
    }
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

#[derive(Default)]
pub struct Level(AtomicU32);
impl Level {
    #[inline]
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
}

/// Everything callbacks report. Plain atomics, so reading never disturbs audio.
pub struct Shared {
    pub epoch: Instant,
    pub mic: FeedClock,
    pub out: FeedClock,
    pub mon: FeedClock,
    pub mon_out: FeedClock,
    pub mic_peak: Peak,
    pub out_peak: Peak,
    pub out_rms: Level,
    /// Gain reduction as `1 - gain`, so that it is a peak too.
    pub limiting: Peak,
    pub gate_open: AtomicBool,
    pub fault: AtomicBool,
    pub panicked: AtomicBool,
    pub load: Level,
    pub gaps: AtomicU32,
    pub processing_ms: Level,
    pub bridge_ms: Level,
    pub capture_ms: Level,
    pub playback_ms: Level,
    pub playing: [AtomicU32; MAX_SOUNDS],
}

impl Shared {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            mic: Default::default(),
            out: Default::default(),
            mon: Default::default(),
            mon_out: Default::default(),
            mic_peak: Default::default(),
            out_peak: Default::default(),
            out_rms: Default::default(),
            limiting: Default::default(),
            gate_open: Default::default(),
            fault: Default::default(),
            panicked: Default::default(),
            load: Default::default(),
            gaps: Default::default(),
            processing_ms: Default::default(),
            bridge_ms: Default::default(),
            capture_ms: Default::default(),
            playback_ms: Default::default(),
            playing: Default::default(),
        }
    }
}

pub enum CoreCmd {
    Graph(Command),
    Mic(Option<Box<ClockBridge>>),
    Monitor(Option<Box<Producer<f32>>>),
}

/// Objects on their way back to be freed outside the callback.
#[allow(dead_code)]
pub enum Trash {
    Dsp(Garbage),
    Mic(Box<ClockBridge>),
    Monitor(Box<Producer<f32>>),
}

/// Which mix the driving device receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mix {
    Route,
    Monitor,
}

pub struct Core {
    graph: LiveGraph,
    mic: Option<Box<ClockBridge>>,
    monitor: Option<Box<Producer<f32>>>,
    cmds: Consumer<CoreCmd>,
    trash: Producer<Trash>,
    shared: Arc<Shared>,
    mix: Mix,
    /// Engine samples per device sample.
    ratio: f64,
    rs: Option<Resampler>,
    block: [f32; MAX_BLOCK],
    at: usize,
    produced: usize,
}

impl Core {
    pub fn new(shared: Arc<Shared>, cmds: Consumer<CoreCmd>, trash: Producer<Trash>, mix: Mix, device_rate: u32) -> Self {
        let ratio = ENGINE_RATE as f64 / device_rate as f64;
        Self {
            graph: LiveGraph::new(ENGINE_RATE),
            mic: None,
            monitor: None,
            cmds,
            trash,
            shared,
            mix,
            ratio,
            rs: (device_rate != ENGINE_RATE as u32).then(|| Resampler::new(ratio)),
            block: [0.0; MAX_BLOCK],
            at: MAX_BLOCK,
            produced: 0,
        }
    }

    /// Takes new settings and prepares the microphone buffer for `frames` device frames.
    pub fn begin(&mut self, frames: usize) {
        while self.trash.slots() > 2 {
            let Ok(cmd) = self.cmds.pop() else { break };
            match cmd {
                CoreCmd::Graph(c) => self.graph.apply(c),
                CoreCmd::Mic(m) => {
                    if let Some(old) = std::mem::replace(&mut self.mic, m) {
                        let _ = self.trash.push(Trash::Mic(old));
                    }
                }
                CoreCmd::Monitor(m) => {
                    if let Some(old) = std::mem::replace(&mut self.monitor, m) {
                        let _ = self.trash.push(Trash::Monitor(old));
                    }
                }
            }
        }
        let engine_frames = (frames as f64 * self.ratio).ceil() as usize + 1;
        let need = engine_frames.saturating_sub(MAX_BLOCK - self.at).div_ceil(MAX_BLOCK) * MAX_BLOCK;
        if let Some(m) = &mut self.mic {
            let BridgeReport { underrun, skipped } = m.begin(need, self.shared.mic.read(self.shared.epoch));
            if underrun || skipped {
                self.shared.gaps.fetch_add(1, Relaxed);
            }
        }
        self.produced = 0;
    }

    fn fill(&mut self) {
        let mut input = [0.0f32; MAX_BLOCK];
        if let Some(m) = &mut self.mic {
            input.iter_mut().for_each(|x| *x = m.sample());
        }
        let (mut route, mut mon) = ([0.0f32; MAX_BLOCK], [0.0f32; MAX_BLOCK]);
        self.graph.process(&input, &mut route, &mut mon);
        if let Some(tx) = &mut self.monitor {
            mon.iter().for_each(|x| {
                let _ = tx.push(*x);
            });
        }
        self.block = if self.mix == Mix::Route { route } else { mon };
        self.at = 0;
        self.produced += MAX_BLOCK;
    }

    #[inline]
    fn engine_sample(&mut self) -> f32 {
        if self.at == MAX_BLOCK {
            self.fill();
        }
        self.at += 1;
        self.block[self.at - 1]
    }

    /// The next sample at the device's rate.
    #[inline]
    pub fn sample(&mut self) -> f32 {
        let Some(mut rs) = self.rs.take() else { return self.engine_sample() };
        let y = rs.next(self.ratio, || self.engine_sample());
        self.rs = Some(rs);
        y
    }

    /// Publishes meters. `spent` is the share of the available time that was used.
    pub fn end(&mut self, spent: f32) {
        while self.trash.slots() > 2 {
            let Some(g) = self.graph.take_garbage() else { break };
            let _ = self.trash.push(Trash::Dsp(g));
        }
        let s = &self.shared;
        if self.monitor.is_some() && self.produced > 0 {
            s.mon.wrote(s.epoch, self.produced);
        }
        let m = self.graph.take_meters();
        s.out_peak.raise(m.output_peak);
        s.out_rms.set(m.output_rms.max(0.0).sqrt());
        s.limiting.raise(1.0 - m.limiter);
        s.gate_open.store(m.gate_open, Relaxed);
        s.fault.store(m.fault, Relaxed);
        s.load.set(s.load.get() + (spent - s.load.get()) * if spent > s.load.get() { 0.2 } else { 0.02 });
        s.processing_ms.set(self.graph.latency() as f32 / ENGINE_RATE * 1000.0);
        s.bridge_ms.set(self.mic.as_ref().map_or(0.0, |m| m.delay_ms()));
        for (a, id) in s.playing.iter().zip(self.graph.playing()) {
            a.store(id, Relaxed);
        }
    }
}

/// Reads the monitor mix on the headphone device's own clock.
pub struct MonitorTap {
    bridge: ClockBridge,
    shared: Arc<Shared>,
}

impl MonitorTap {
    pub fn new(bridge: ClockBridge, shared: Arc<Shared>) -> Self {
        Self { bridge, shared }
    }
    pub fn begin(&mut self, frames: usize) {
        self.bridge.begin(frames, self.shared.mon.read(self.shared.epoch));
    }
    #[inline]
    pub fn sample(&mut self) -> f32 {
        self.bridge.sample()
    }
}
