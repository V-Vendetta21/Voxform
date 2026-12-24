//! A built preset, and the slot that swaps one for another without a click.

use crate::preset::{Preset, Resolved};
use crate::stages::{self, Quality, Stage};
use crate::util::*;

/// An instantiated effect chain. Building one allocates, so it happens off the audio thread; the
/// finished chain is then handed over by pointer.
pub struct Chain {
    stages: Vec<Box<dyn Stage>>,
    ids: Vec<&'static str>,
    gain: Smooth,
    latency: usize,
}

impl Chain {
    pub fn empty(sr: f32) -> Self {
        Self { stages: Vec::new(), ids: Vec::new(), gain: Smooth::new(1.0, sr, 20.0), latency: 0 }
    }

    pub fn from_preset(preset: &Preset, intensity: f32, sr: f32, quality: Quality) -> Self {
        let gain = preset.gain_db * intensity.clamp(0.0, 1.0);
        Self::from_resolved(&preset.resolve(intensity), gain, sr, quality)
    }

    pub fn from_resolved(list: &[Resolved], gain_db: f32, sr: f32, quality: Quality) -> Self {
        let mut stages = Vec::with_capacity(list.len());
        let mut ids = Vec::with_capacity(list.len());
        for r in list {
            if let Some(s) = stages::build(r.stage, sr, quality, &r.values) {
                stages.push(s);
                ids.push(r.stage);
            }
        }
        let latency = stages.iter().map(|s| s.latency()).sum();
        Self { stages, ids, gain: Smooth::new(db_to_gain(gain_db), sr, 20.0), latency }
    }

    pub fn latency(&self) -> usize {
        self.latency
    }
    pub fn stage_ids(&self) -> &[&'static str] {
        &self.ids
    }
    pub fn set(&mut self, stage: usize, param: usize, value: f32) {
        if let Some(s) = self.stages.get_mut(stage) {
            s.set(param, value);
        }
    }
    pub fn set_gain_db(&mut self, db: f32) {
        self.gain.set(db_to_gain(db));
    }
    pub fn process(&mut self, buf: &mut [f32]) {
        for s in &mut self.stages {
            s.process(buf);
        }
        ramp(buf, self.gain.step(), |x, g| *x *= g);
    }
    pub fn reset(&mut self) {
        self.stages.iter_mut().for_each(|s| s.reset());
    }
}

/// Holds the running chain and, during a switch, the incoming one.
///
/// The incoming chain first runs silently for its own latency (otherwise the crossfade would dip
/// into empty delay lines), then both are mixed over 24 ms.
pub struct Slot {
    cur: Box<Chain>,
    next: Option<Box<Chain>>,
    warm: usize,
    fade: f32,
    step: f32,
    warm_extra: usize,
    retired: [Option<Box<Chain>>; 4],
    scratch: [f32; MAX_BLOCK],
}

impl Slot {
    pub fn new(sr: f32) -> Self {
        Self {
            cur: Box::new(Chain::empty(sr)),
            next: None,
            warm: 0,
            fade: 0.0,
            step: 1.0 / (0.024 * sr),
            warm_extra: (0.012 * sr) as usize,
            retired: Default::default(),
            scratch: [0.0; MAX_BLOCK],
        }
    }

    fn retire(&mut self, chain: Box<Chain>) {
        if let Some(free) = self.retired.iter_mut().find(|r| r.is_none()) {
            *free = Some(chain);
        }
        // With every place taken the chain is dropped here. That frees memory on the audio
        // thread, but needs four switches inside one callback to happen.
    }

    /// Queues `chain`. If a switch is already in progress the newer request wins.
    pub fn swap(&mut self, chain: Box<Chain>) {
        if let Some(old) = self.next.take() {
            if self.fade > 0.5 {
                let cur = std::mem::replace(&mut self.cur, old);
                self.retire(cur);
            } else {
                self.retire(old);
            }
        }
        self.warm = chain.latency() + self.warm_extra;
        self.fade = 0.0;
        self.next = Some(chain);
    }

    /// Chains that finished playing, to be freed on another thread.
    pub fn take_retired(&mut self) -> Option<Box<Chain>> {
        self.retired.iter_mut().find_map(|r| r.take())
    }

    /// The chain that live parameter changes should reach.
    pub fn target(&mut self) -> &mut Chain {
        self.next.as_mut().unwrap_or(&mut self.cur)
    }

    pub fn latency(&self) -> usize {
        self.next.as_ref().unwrap_or(&self.cur).latency()
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        let Some(next) = self.next.as_mut() else {
            self.cur.process(buf);
            return;
        };
        let n = buf.len();
        self.scratch[..n].copy_from_slice(buf);
        next.process(&mut self.scratch[..n]);
        self.cur.process(buf);
        if self.warm > 0 {
            self.warm = self.warm.saturating_sub(n);
            return;
        }
        for (x, y) in buf.iter_mut().zip(&self.scratch[..n]) {
            self.fade = (self.fade + self.step).min(1.0);
            *x += (*y - *x) * self.fade;
        }
        if self.fade >= 1.0 {
            if let Some(next) = self.next.take() {
                let old = std::mem::replace(&mut self.cur, next);
                self.retire(old);
            }
        }
    }

    pub fn reset(&mut self) {
        self.cur.reset();
        if let Some(n) = &mut self.next {
            n.reset();
        }
    }
}
