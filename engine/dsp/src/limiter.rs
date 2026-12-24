//! Look-ahead peak limiter. The output never exceeds the ceiling.

use crate::util::*;

const MAX_LOOK: usize = 128;

pub struct Limiter {
    look: usize,
    delay: DelayLine,
    ceiling: f32,
    /// Monotonic queue of (sample index, gain) giving the sliding-window minimum in O(1).
    q: [(u32, f32); MAX_LOOK + 2],
    head: usize,
    len: usize,
    t: u32,
    held: f32,
    release: f32,
    avg: [f32; MAX_LOOK],
    avg_i: usize,
    avg_sum: f64,
    min_gain: f32,
}

impl Limiter {
    pub fn new(sr: f32, ceiling_db: f32) -> Self {
        let look = ((0.0015 * sr) as usize).clamp(8, MAX_LOOK);
        Self {
            look,
            delay: DelayLine::new(look + 1),
            ceiling: db_to_gain(ceiling_db),
            q: [(0, 1.0); MAX_LOOK + 2],
            head: 0,
            len: 0,
            t: 0,
            held: 1.0,
            release: 1.0 - (-1.0 / (0.09 * sr)).exp(),
            avg: [1.0; MAX_LOOK],
            avg_i: 0,
            avg_sum: look as f64,
            min_gain: 1.0,
        }
    }

    pub fn latency(&self) -> usize {
        self.look
    }

    /// Lowest gain applied since the last call, for the limiter light.
    pub fn take_min_gain(&mut self) -> f32 {
        std::mem::replace(&mut self.min_gain, 1.0)
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        let cap = self.q.len();
        for x in buf.iter_mut() {
            let v = if x.is_finite() { *x } else { 0.0 };
            let need = if v.abs() > self.ceiling { self.ceiling / v.abs() } else { 1.0 };
            while self.len > 0 && self.q[(self.head + self.len - 1) % cap].1 >= need {
                self.len -= 1;
            }
            self.q[(self.head + self.len) % cap] = (self.t, need);
            self.len += 1;
            while self.t.wrapping_sub(self.q[self.head].0) > self.look as u32 {
                self.head = (self.head + 1) % cap;
                self.len -= 1;
            }
            self.t = self.t.wrapping_add(1);
            let floor = self.q[self.head].1;
            self.held = floor.min(self.held + (1.0 - self.held) * self.release);
            // Box average of the held minimum: a smooth attack that is complete when the peak arrives.
            self.avg_sum += (self.held - self.avg[self.avg_i]) as f64;
            self.avg[self.avg_i] = self.held;
            self.avg_i = (self.avg_i + 1) % self.look;
            let g = (self.avg_sum / self.look as f64) as f32;
            self.min_gain = self.min_gain.min(g);
            self.delay.push(v);
            *x = (self.delay.read(self.look) * g).clamp(-self.ceiling, self.ceiling);
        }
    }

    pub fn reset(&mut self) {
        self.delay.reset();
        self.len = 0;
        self.held = 1.0;
        self.avg.fill(1.0);
        self.avg_sum = self.look as f64;
    }
}
