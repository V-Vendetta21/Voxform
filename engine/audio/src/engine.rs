//! The controller thread and the handle applications use.

use crate::{
    core::{Core, CoreCmd, Mix, MonitorTap, Shared, Trash},
    io::{resolve, DeviceInfo, DeviceList, Failure, Host, OnError, Opened, Source},
    resample::ClockBridge,
    ENGINE_RATE,
};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};
use voxform_dsp::{graph::PROBE_HZ, preset::Resolved, Chain, Cleanup, Command, Play, Preset, Quality};
use voxform_platform::{conflict, Conflict};

/// Ids are stable while a driver stays installed, names survive a reinstall; both are kept.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DeviceRef {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    #[default]
    Mix,
    Left,
    Right,
}

/// Trade-off between delay and resistance to dropouts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LatencyMode {
    Low,
    #[default]
    Balanced,
    Safe,
}

impl LatencyMode {
    fn buffer_ms(self) -> f32 {
        match self {
            Self::Low => 5.0,
            Self::Balanced => 10.0,
            Self::Safe => 20.0,
        }
    }
    fn margin(self) -> f64 {
        match self {
            Self::Low => 0.0015,
            Self::Balanced => 0.004,
            Self::Safe => 0.012,
        }
    }
    pub fn quality(self) -> Quality {
        match self {
            Self::Low => Quality::Low,
            Self::Balanced => Quality::Balanced,
            Self::Safe => Quality::High,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EngineConfig {
    /// Master switch. When off, no device is open, the microphone included.
    pub running: bool,
    /// `None` follows the system default.
    pub input: Option<DeviceRef>,
    pub input_channel: Channel,
    /// Playback side of the virtual cable. `None` means no route has been chosen; Voxform never
    /// sends the processed voice to ordinary speakers on its own.
    pub route: Option<DeviceRef>,
    /// `None` follows the system default.
    pub monitor_device: Option<DeviceRef>,
    pub monitor: bool,
    pub monitor_level: f32,
    pub latency: LatencyMode,
    pub trim_db: f32,
    pub output_db: f32,
    pub sound_level: f32,
    pub bypass: bool,
    pub muted: bool,
    pub cleanup: Cleanup,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            running: false,
            input: None,
            input_channel: Channel::Mix,
            route: None,
            monitor_device: None,
            monitor: false,
            monitor_level: 0.7,
            latency: LatencyMode::Balanced,
            trim_db: 0.0,
            output_db: 0.0,
            sound_level: 0.8,
            bypass: false,
            muted: false,
            cleanup: Cleanup::default(),
        }
    }
}

impl EngineConfig {
    pub fn sanitized(mut self) -> Self {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.monitor_level = fix(self.monitor_level, 0.0, 1.0, 0.7);
        self.trim_db = fix(self.trim_db, -24.0, 24.0, 0.0);
        self.output_db = fix(self.output_db, -60.0, 12.0, 0.0);
        self.sound_level = fix(self.sound_level, 0.0, 1.0, 0.8);
        self.cleanup = self.cleanup.sanitized();
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UnitState {
    #[default]
    Off,
    Live,
    /// Wanted, but not possible at the moment. Retried automatically.
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    NotFound,
    Busy,
    Denied,
    Unsupported,
    /// This choice would feed audio back into itself.
    Loop,
    /// The device stopped delivering audio.
    Stalled,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Unit {
    pub state: UnitState,
    pub device: Option<String>,
    pub rate: Option<u32>,
    pub reason: Option<Reason>,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    pub running: bool,
    pub mic: Unit,
    pub route: Unit,
    pub monitor: Unit,
    /// A voice misbehaved and has been taken out of the path; the dry signal is playing.
    pub fault: bool,
    /// How often a stream had to be reopened since start.
    pub recoveries: u32,
}

impl Status {
    /// Something is being played to, so sounds and voices are audible somewhere.
    pub fn audible(&self) -> bool {
        self.route.state == UnitState::Live || self.monitor.state == UnitState::Live
    }
}

/// Estimated mic-to-route delay in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Latency {
    pub total: f32,
    /// Reported by the capture device.
    pub capture: f32,
    /// Buffer between the two devices' clocks.
    pub buffer: f32,
    /// Voices, soundspaces and noise suppression.
    pub processing: f32,
    /// Reported by the output device.
    pub playback: f32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Meters {
    /// Peaks since the previous call, linear.
    pub mic: f32,
    pub out: f32,
    pub out_rms: f32,
    /// 0 = limiter idle, 1 = fully closed.
    pub limiting: f32,
    pub gate_open: bool,
    /// Share of the callback's time budget in use.
    pub load: f32,
    /// Interruptions since start.
    pub gaps: u32,
    pub latency: Latency,
    pub playing: Vec<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Verification {
    pub ok: bool,
    /// The recording endpoint that was listened to.
    pub capture: Option<String>,
    /// Probe level at the far end and the level at the same frequencies before the probe, in dBFS.
    pub heard_db: f32,
    pub before_db: f32,
    pub message: String,
}

enum Msg {
    Config(Box<EngineConfig>),
    Voice(Option<Box<(Vec<Resolved>, f32)>>),
    Space(Option<Box<(Vec<Resolved>, f32)>>),
    Graph(Command),
    Devices(Sender<DeviceList>),
    Lost { unit: Which, epoch: u64, why: Failure },
    Sync(Sender<()>),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Mic,
    Driver,
    Monitor,
}

/// Handle to the audio engine. Dropping it closes every device.
pub struct Engine {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    status: Arc<Mutex<Status>>,
    trim: Mutex<f32>,
    thread: Option<JoinHandle<()>>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared::new());
        let status = Arc::new(Mutex::new(Status::default()));
        let ctl = (tx.clone(), shared.clone(), status.clone());
        let thread = std::thread::Builder::new()
            .name("voxform-audio".into())
            // Streams are not `Send` on every platform, so the thread that opens them keeps them.
            .spawn(move || Controller::new(rx, ctl.0, ctl.1, ctl.2).run())
            .expect("cannot start the audio thread");
        Self { tx, shared, status, trim: Mutex::new(1.0), thread: Some(thread) }
    }

    fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
    }

    pub fn configure(&self, cfg: EngineConfig) {
        let cfg = cfg.sanitized();
        *self.trim.lock().unwrap() = 10f32.powf(cfg.trim_db / 20.0);
        self.send(Msg::Config(Box::new(cfg)));
    }

    /// Selects a voice, or an age when `preset` came from [`Preset::at_age`]. `intensity` is 0 to 1.
    pub fn set_voice(&self, preset: Option<&Preset>, intensity: f32) {
        self.send(Msg::Voice(preset.map(|p| Box::new((p.resolve(intensity), p.gain_db)))));
    }

    pub fn set_space(&self, preset: Option<&Preset>, intensity: f32) {
        self.send(Msg::Space(preset.map(|p| Box::new((p.resolve(intensity), p.gain_db)))));
    }

    pub fn play(&self, p: Play) {
        self.send(Msg::Graph(Command::Play(Box::new(p))));
    }
    pub fn stop_sound(&self, id: u32) {
        self.send(Msg::Graph(Command::StopSound(id)));
    }
    pub fn stop_all_sounds(&self) {
        self.send(Msg::Graph(Command::StopAllSounds));
    }
    /// Puts the voice back into the path after a fault.
    pub fn clear_fault(&self) {
        self.send(Msg::Graph(Command::ClearFault));
    }

    pub fn status(&self) -> Status {
        let mut s = self.status.lock().unwrap().clone();
        s.fault |= self.shared.fault.load(Relaxed) && s.audible();
        s
    }

    /// Lists devices. May take a moment, so do not call it from a UI thread.
    pub fn devices(&self) -> DeviceList {
        let (tx, rx) = mpsc::channel();
        self.send(Msg::Devices(tx));
        rx.recv_timeout(Duration::from_secs(5)).unwrap_or_default()
    }

    /// Waits until everything sent so far has been acted on.
    pub fn settle(&self) {
        let (tx, rx) = mpsc::channel();
        self.send(Msg::Sync(tx));
        let _ = rx.recv_timeout(Duration::from_secs(5));
    }

    pub fn meters(&self) -> Meters {
        let s = &self.shared;
        let st = self.status.lock().unwrap();
        let live = st.audible();
        let mic = st.mic.state == UnitState::Live;
        drop(st);
        let mut m = Meters {
            mic: s.mic_peak.take() * *self.trim.lock().unwrap(),
            out: s.out_peak.take(),
            out_rms: s.out_rms.get(),
            limiting: s.limiting.take(),
            gate_open: s.gate_open.load(Relaxed),
            load: s.load.get(),
            gaps: s.gaps.load(Relaxed),
            ..Default::default()
        };
        if live {
            m.playing = s.playing.iter().map(|p| p.load(Relaxed)).filter(|p| *p != 0).collect();
        } else {
            (m.out, m.out_rms, m.limiting, m.load) = (0.0, 0.0, 0.0, 0.0);
        }
        if live && mic {
            let mut l = Latency {
                capture: s.capture_ms.get(),
                buffer: s.bridge_ms.get(),
                processing: s.processing_ms.get(),
                playback: s.playback_ms.get(),
                total: 0.0,
            };
            l.total = l.capture + l.buffer + l.processing + l.playback;
            m.latency = l;
        }
        if !mic {
            m.mic = 0.0;
        }
        m
    }

    /// Plays a quiet two-tone signal into the route and listens for it at the recording endpoint
    /// that other applications would use. Takes about a second and a half; blocks.
    pub fn verify_route(&self) -> Verification {
        let fail =
            |m: &str, capture: Option<String>| Verification { message: m.into(), capture, heard_db: -120.0, before_db: -120.0, ok: false };
        let st = self.status();
        if st.route.state != UnitState::Live {
            return fail("The virtual route is not open. Choose a route first.", None);
        }
        let list = self.devices();
        let Some(out) = list.outputs.iter().find(|d| Some(&d.name) == st.route.device.as_ref()) else {
            return fail("The route device has disappeared.", None);
        };
        let Some(capture) = out.capture.clone() else {
            return fail("This output is not a virtual cable Voxform knows, so there is no recording side to listen to.", None);
        };
        let Some(dev) = list.inputs.iter().find(|d| d.name == capture) else {
            return fail("The recording side of the cable was not found.", Some(capture));
        };

        // A private set of counters: this second capture stream must not disturb the live meters.
        let shared = Arc::new(Shared::new());
        let mut rx: Option<(Consumer<f32>, u32)> = None;
        let opened = Host::open().open_input(
            dev,
            10.0,
            Channel::Left,
            &shared,
            &mut |rate| {
                let (tx, r) = RingBuffer::new(rate as usize);
                rx = Some((r, rate));
                tx
            },
            &|| Box::new(|_| {}) as OnError,
        );
        let stream = match opened {
            Ok(s) => s,
            Err((Reason::Denied, _)) => {
                return fail("Access to the recording side was denied. Check the system's microphone privacy setting.", Some(capture))
            }
            Err((_, d)) => return fail(&format!("The recording side could not be opened. {d}"), Some(capture)),
        };
        let (mut rx, rate) = rx.expect("the stream was built with a ring");
        let mut listen = |ms: u64| -> f32 {
            let window = rate as usize / 10;
            let (mut buf, mut best) = (Vec::with_capacity(window), 0.0f32);
            let until = Instant::now() + Duration::from_millis(ms);
            while Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
                while let Ok(x) = rx.pop() {
                    buf.push(x);
                    if buf.len() == window {
                        // Both tones have to be there; music or speech rarely has exactly these two.
                        let both = PROBE_HZ.iter().map(|f| amplitude(&buf, *f, rate as f32)).fold(f32::MAX, f32::min);
                        best = best.max(both);
                        buf.clear();
                    }
                }
            }
            best
        };
        listen(250);
        let before = listen(400);
        self.send(Msg::Graph(Command::Probe(true)));
        let heard = listen(700);
        self.send(Msg::Graph(Command::Probe(false)));
        drop(stream);
        let db = |x: f32| 20.0 * x.max(1e-6).log10();
        let ok = heard > 0.0002 && heard > before * 4.0;
        let message = if !ok {
            "The test signal did not arrive at the recording side. Check that neither side of the cable is muted or disabled in the system's sound settings."
        } else if heard < 0.012 {
            "The route works, but the signal arrives very quietly. Raise the cable's volume in the system's sound settings."
        } else {
            "The route works. Audio from Voxform arrives where other applications listen."
        };
        Verification { ok, capture: Some(capture), heard_db: db(heard), before_db: db(before), message: message.into() }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.send(Msg::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Goertzel magnitude of one frequency.
fn amplitude(x: &[f32], hz: f32, rate: f32) -> f32 {
    let w = std::f32::consts::TAU * hz / rate;
    let c = 2.0 * w.cos();
    let (mut a, mut b) = (0.0f32, 0.0f32);
    for (i, v) in x.iter().enumerate() {
        let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / x.len() as f32).cos();
        let t = v * hann + c * a - b;
        b = a;
        a = t;
    }
    (a * a + b * b - c * a * b).max(0.0).sqrt() * 4.0 / x.len() as f32
}

struct Driver {
    opened: Opened,
    mix: Mix,
    cmds: Producer<CoreCmd>,
    trash: Consumer<Trash>,
}

/// What is loaded into a chain slot, so that small changes can be sent as parameter moves.
#[derive(Default)]
struct Loaded {
    list: Vec<Resolved>,
    gain: f32,
}

#[derive(Default)]
struct Retry {
    after: Option<Instant>,
    step: u32,
    why: Option<Failure>,
}

impl Retry {
    fn failed(&mut self, why: Failure) {
        let ms = 300u64 << self.step.min(4);
        self.after = Some(Instant::now() + Duration::from_millis(ms));
        self.step += 1;
        self.why = Some(why);
    }
    fn due(&self) -> bool {
        self.after.is_none_or(|t| Instant::now() >= t)
    }
    fn ok(&mut self) {
        // The step count survives until the stream has proven itself, see `Controller::tick`.
        self.after = None;
        self.why = None;
    }
}

#[derive(Default)]
struct Watch {
    ticks: u64,
    since: Option<Instant>,
}

impl Watch {
    /// True when the counter has not moved for `limit`.
    fn stalled(&mut self, ticks: u64, limit: Duration) -> bool {
        let now = Instant::now();
        if ticks != self.ticks || self.since.is_none() {
            self.ticks = ticks;
            self.since = Some(now);
        }
        self.since.is_some_and(|s| now - s > limit)
    }
}

struct Controller {
    rx: Receiver<Msg>,
    tx: Sender<Msg>,
    shared: Arc<Shared>,
    status: Arc<Mutex<Status>>,
    host: Host,
    list: DeviceList,
    listed: Instant,
    cfg: EngineConfig,
    voice: Loaded,
    space: Loaded,
    driver: Option<Driver>,
    mic: Option<Opened>,
    monitor: Option<Opened>,
    /// Counts stream generations so that late errors from a closed stream are ignored.
    epoch: u64,
    epochs: [u64; 3],
    retry: [Retry; 3],
    watch: [Watch; 3],
    good_since: Instant,
    dirty: bool,
    resync: bool,
    /// The voice was dropped because processing panicked.
    crashed: bool,
    recoveries: u32,
}

impl Controller {
    fn new(rx: Receiver<Msg>, tx: Sender<Msg>, shared: Arc<Shared>, status: Arc<Mutex<Status>>) -> Self {
        Self {
            rx,
            tx,
            shared,
            status,
            host: Host::open(),
            list: DeviceList::default(),
            listed: Instant::now() - Duration::from_secs(60),
            cfg: EngineConfig::default(),
            voice: Loaded::default(),
            space: Loaded::default(),
            driver: None,
            mic: None,
            monitor: None,
            epoch: 0,
            epochs: [0; 3],
            retry: Default::default(),
            watch: Default::default(),
            good_since: Instant::now(),
            dirty: false,
            resync: false,
            crashed: false,
            recoveries: 0,
        }
    }

    fn run(mut self) {
        loop {
            match self.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(m) => {
                    let mut next = Some(m);
                    while let Some(m) = next {
                        if !self.handle(m) {
                            return;
                        }
                        next = self.rx.try_recv().ok();
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            self.tick();
        }
    }

    fn handle(&mut self, m: Msg) -> bool {
        match m {
            Msg::Config(c) => {
                let old = std::mem::replace(&mut self.cfg, *c);
                let c = &self.cfg;
                if old.input_channel != c.input_channel || old.latency != c.latency {
                    self.mic = None;
                    self.dirty = true;
                }
                if old.latency != c.latency {
                    (self.driver, self.monitor) = (None, None);
                }
                if (old.running, &old.input, &old.route, &old.monitor_device, old.monitor)
                    != (c.running, &c.input, &c.route, &c.monitor_device, c.monitor)
                {
                    self.dirty = true;
                    self.retry = Default::default();
                }
                self.send_settings(&old, false);
            }
            Msg::Voice(p) => {
                self.crashed = false;
                self.load(true, p.map(|b| *b).unwrap_or_default());
            }
            Msg::Space(p) => self.load(false, p.map(|b| *b).unwrap_or_default()),
            Msg::Graph(c) => {
                self.push(c);
            }
            Msg::Devices(tx) => {
                self.refresh();
                let _ = tx.send(self.list.clone());
                // Asking puts off the next check, so a device that is back has to be opened now.
                self.reconcile();
            }
            Msg::Lost { unit, epoch, why } => {
                if self.epochs[unit as usize] == epoch {
                    self.lose(unit, why);
                }
            }
            Msg::Sync(tx) => {
                self.tick();
                let _ = tx.send(());
            }
            Msg::Quit => return false,
        }
        true
    }

    fn refresh(&mut self) {
        self.list = self.host.list();
        if self.list.inputs.is_empty() && self.list.outputs.is_empty() {
            // The sound service may have restarted; an old connection never comes back by itself.
            if let Some(h) = self.host.reopen() {
                self.host = h;
                self.list = self.host.list();
            }
        }
        self.listed = Instant::now();
    }

    fn lose(&mut self, unit: Which, why: Failure) {
        match unit {
            Which::Mic => self.mic = None,
            Which::Monitor => self.monitor = None,
            // The microphone's ring ends in the core, so both go together.
            Which::Driver => (self.driver, self.mic, self.monitor) = (None, None, None),
        }
        self.recoveries += 1;
        self.retry[unit as usize].failed(why);
        self.dirty = true;
    }

    fn tick(&mut self) {
        if let Some(d) = &mut self.driver {
            while d.trash.pop().is_ok() {}
        }
        if self.shared.panicked.swap(false, Relaxed) {
            // A bug in a voice must not end the call: start over without it.
            self.voice = Loaded::default();
            self.space = Loaded::default();
            self.crashed = true;
            self.lose(Which::Driver, (Reason::Failed, "processing stopped unexpectedly".into()));
        }
        let limit = Duration::from_millis(2000);
        let stalled = |w: &mut Watch, open: bool, ticks: u64| {
            if !open {
                *w = Watch::default();
            }
            open && w.stalled(ticks, limit)
        };
        let s = self.shared.clone();
        for (unit, open, ticks) in [
            (Which::Driver, self.driver.is_some(), s.out.ticks()),
            (Which::Mic, self.mic.is_some(), s.mic.ticks()),
            (Which::Monitor, self.monitor.is_some(), s.mon_out.ticks()),
        ] {
            if stalled(&mut self.watch[unit as usize], open, ticks) {
                self.watch[unit as usize] = Watch::default();
                self.lose(unit, (Reason::Stalled, String::new()));
            }
        }
        // Default devices change and unplugged ones return without any event we could rely on.
        let waiting = self.retry.iter().any(|r| r.after.is_some());
        let poll = self.listed.elapsed() > Duration::from_millis(if waiting { 700 } else { 2000 });
        if self.cfg.running && (poll || self.dirty) {
            self.refresh();
            self.dirty = true;
        }
        if self.dirty {
            self.dirty = false;
            self.reconcile();
        }
        if self.resync {
            self.resync = false;
            self.send_all();
        }
        if self.retry.iter().any(|r| r.after.is_some()) {
            self.good_since = Instant::now();
        } else if self.good_since.elapsed() > Duration::from_secs(10) {
            self.retry.iter_mut().for_each(|r| r.step = 0);
        }
    }

    /// Opens and closes streams until reality matches the configuration.
    fn reconcile(&mut self) {
        if !self.cfg.running {
            (self.driver, self.mic, self.monitor) = (None, None, None);
            self.publish(None, None, None);
            return;
        }
        let missing = || (Reason::NotFound, String::new());
        let input = resolve(&self.list.inputs, &self.cfg.input).cloned().ok_or_else(missing);
        let route = self.cfg.route.as_ref().map(|r| resolve(&self.list.outputs, &Some(r.clone())).cloned().ok_or_else(missing));
        let monitor = self.cfg.monitor.then(|| resolve(&self.list.outputs, &self.cfg.monitor_device).cloned().ok_or_else(missing));

        // Combinations that would howl are refused even if only the system default causes them.
        let name = |d: &Option<Result<DeviceInfo, Failure>>| d.as_ref().and_then(|d| d.as_ref().ok()).map(|d| d.name.clone());
        let (rn, mn) = (name(&route), name(&monitor));
        let input = match input {
            Ok(i) if conflict(Some(&i.name), rn.as_deref(), None) == Some(Conflict::MicIsRoute) => Err((Reason::Loop, i.name)),
            other => other,
        };
        let monitor = match monitor {
            Some(Ok(m)) if conflict(None, rn.as_deref(), mn.as_deref()) == Some(Conflict::MonitorIsRoute) => {
                Some(Err((Reason::Loop, m.name)))
            }
            other => other,
        };

        // The route drives processing. Without one, the monitor does.
        let mut want: Vec<(Mix, DeviceInfo, Which)> = Vec::new();
        if let Some(Ok(r)) = &route {
            want.push((Mix::Route, r.clone(), Which::Driver));
        }
        if let Some(Ok(m)) = &monitor {
            want.push((Mix::Monitor, m.clone(), Which::Monitor));
        }
        let current = self.driver.as_ref().map(|d| (d.mix, d.opened.id.clone()));
        let mut settled = false;
        for (mix, dev, unit) in &want {
            if current == Some((*mix, dev.id.clone())) {
                settled = true;
                break;
            }
            if !self.retry[*unit as usize].due() {
                continue;
            }
            if *mix == Mix::Monitor {
                // Same device in a different role: release it first.
                self.monitor = None;
            }
            match self.open_driver(*mix, dev) {
                Ok(d) => {
                    (self.mic, self.monitor) = (None, None);
                    self.driver = Some(d);
                    self.retry[*unit as usize].ok();
                    self.watch = Default::default();
                    self.send_all();
                    settled = true;
                    break;
                }
                Err(e) => self.retry[*unit as usize].failed(e),
            }
        }
        if !settled && current.as_ref().is_some_and(|c| !want.iter().any(|w| (w.0, &w.1.id) == (c.0, &c.1))) {
            (self.driver, self.mic, self.monitor) = (None, None, None);
        }

        match &input {
            Ok(dev) => {
                if self.mic.as_ref().is_some_and(|m| m.id != dev.id) {
                    self.mic = None;
                }
                if self.mic.is_none() && self.retry[Which::Mic as usize].due() {
                    match self.open_mic(dev) {
                        Ok(m) => {
                            self.mic = Some(m);
                            self.retry[Which::Mic as usize].ok();
                            self.watch[Which::Mic as usize] = Watch::default();
                        }
                        Err(e) => self.retry[Which::Mic as usize].failed(e),
                    }
                }
            }
            Err(_) => {
                if self.mic.take().is_some() {
                    self.send_core(CoreCmd::Mic(None));
                }
            }
        }

        let route_drives = self.driver.as_ref().is_some_and(|d| d.mix == Mix::Route);
        match &monitor {
            Some(Ok(dev)) if route_drives => {
                if self.monitor.as_ref().is_some_and(|m| m.id != dev.id) {
                    self.monitor = None;
                }
                if self.monitor.is_none() && self.retry[Which::Monitor as usize].due() {
                    match self.open_monitor(dev) {
                        Ok(m) => {
                            self.monitor = Some(m);
                            self.retry[Which::Monitor as usize].ok();
                            self.watch[Which::Monitor as usize] = Watch::default();
                        }
                        Err(e) => self.retry[Which::Monitor as usize].failed(e),
                    }
                }
            }
            _ => {
                if self.monitor.take().is_some() {
                    self.send_core(CoreCmd::Monitor(None));
                }
            }
        }
        self.publish(Some(input), route, monitor);
    }

    fn publish(
        &mut self,
        input: Option<Result<DeviceInfo, Failure>>,
        route: Option<Result<DeviceInfo, Failure>>,
        monitor: Option<Result<DeviceInfo, Failure>>,
    ) {
        let unit = |open: Option<&Opened>, want: Option<Result<DeviceInfo, Failure>>, retry: &Retry, wanted: &Option<DeviceRef>| -> Unit {
            if let Some(o) = open {
                return Unit { state: UnitState::Live, device: Some(o.name.clone()), rate: Some(o.rate), ..Default::default() };
            }
            let named = wanted.as_ref().map(|w| w.name.clone());
            let text = |s: &String| (!s.is_empty()).then(|| s.clone());
            match want {
                None => Unit::default(),
                Some(Err((r, d))) => Unit { state: UnitState::Waiting, device: named, reason: Some(r), detail: text(&d), rate: None },
                Some(Ok(dev)) => {
                    let (r, d) = retry.why.clone().unwrap_or((Reason::Failed, String::new()));
                    Unit { state: UnitState::Waiting, device: Some(dev.name), reason: Some(r), detail: text(&d), rate: None }
                }
            }
        };
        let drv = |m: Mix| self.driver.as_ref().filter(|d| d.mix == m).map(|d| &d.opened);
        let s = Status {
            running: self.cfg.running,
            mic: unit(self.mic.as_ref(), input, &self.retry[0], &self.cfg.input),
            route: unit(drv(Mix::Route), route, &self.retry[1], &self.cfg.route),
            monitor: unit(self.monitor.as_ref().or(drv(Mix::Monitor)), monitor, &self.retry[2], &self.cfg.monitor_device),
            fault: self.crashed,
            recoveries: self.recoveries,
        };
        *self.status.lock().unwrap() = s;
    }

    fn on_error(&mut self, unit: Which) -> impl Fn() -> OnError {
        self.epoch += 1;
        self.epochs[unit as usize] = self.epoch;
        let (tx, epoch) = (self.tx.clone(), self.epoch);
        move || {
            let tx = tx.clone();
            Box::new(move |why| {
                let _ = tx.send(Msg::Lost { unit, epoch, why });
            })
        }
    }

    fn open_driver(&mut self, mix: Mix, dev: &DeviceInfo) -> Result<Driver, Failure> {
        let err = self.on_error(Which::Driver);
        let mut ends = None;
        let shared = self.shared.clone();
        let opened = self.host.open_output(
            dev,
            self.cfg.latency.buffer_ms(),
            &self.shared,
            &mut |rate| {
                let (cmds, crx) = RingBuffer::new(512);
                let (ttx, trash) = RingBuffer::new(1024);
                ends = Some((cmds, trash));
                Source::Core(Box::new(Core::new(shared.clone(), crx, ttx, mix, rate)))
            },
            &err,
        )?;
        let (cmds, trash) = ends.expect("the stream was built with a core");
        Ok(Driver { opened, mix, cmds, trash })
    }

    fn open_mic(&mut self, dev: &DeviceInfo) -> Result<Opened, Failure> {
        let err = self.on_error(Which::Mic);
        let margin = self.cfg.latency.margin();
        let mut bridge = None;
        let o = self.host.open_input(
            dev,
            self.cfg.latency.buffer_ms(),
            self.cfg.input_channel,
            &self.shared,
            &mut |rate| {
                let (tx, rx) = RingBuffer::new(rate as usize / 4);
                bridge = Some(ClockBridge::new(rx, rate as f64, ENGINE_RATE as f64, margin));
                tx
            },
            &err,
        )?;
        self.send_core(CoreCmd::Mic(bridge.map(Box::new)));
        Ok(o)
    }

    fn open_monitor(&mut self, dev: &DeviceInfo) -> Result<Opened, Failure> {
        let err = self.on_error(Which::Monitor);
        let margin = self.cfg.latency.margin();
        let shared = self.shared.clone();
        let mut tx = None;
        shared.mon.reset();
        let o = self.host.open_output(
            dev,
            self.cfg.latency.buffer_ms(),
            &self.shared,
            &mut |rate| {
                let (p, rx) = RingBuffer::new(ENGINE_RATE as usize / 4);
                tx = Some(p);
                let b = ClockBridge::new(rx, ENGINE_RATE as f64, rate as f64, margin);
                Source::Tap(Box::new(MonitorTap::new(b, shared.clone())))
            },
            &err,
        )?;
        self.send_core(CoreCmd::Monitor(tx.map(Box::new)));
        Ok(o)
    }

    fn send_core(&mut self, c: CoreCmd) {
        if let Some(d) = &mut self.driver {
            if d.cmds.push(c).is_err() {
                self.resync = true;
            }
        }
    }

    fn push(&mut self, c: Command) {
        self.send_core(CoreCmd::Graph(c));
    }

    fn send_settings(&mut self, old: &EngineConfig, all: bool) {
        let c = self.cfg.clone();
        macro_rules! diff {
            ($($f:ident => $e:expr),*) => { $(if all || old.$f != c.$f { self.push($e); })* };
        }
        diff!(
            trim_db => Command::Trim(c.trim_db),
            output_db => Command::Output(c.output_db),
            sound_level => Command::SoundLevel(c.sound_level),
            bypass => Command::Bypass(c.bypass),
            muted => Command::Mute(c.muted),
            cleanup => Command::Cleanup(c.cleanup),
            monitor_level => Command::Monitor(c.monitor_level)
        );
    }

    fn send_all(&mut self) {
        let c = self.cfg.clone();
        self.send_settings(&c, true);
        self.send_chain(true);
        self.send_chain(false);
    }

    fn send_chain(&mut self, voice: bool) {
        let l = if voice { &self.voice } else { &self.space };
        let chain = Box::new(Chain::from_resolved(&l.list, l.gain, ENGINE_RATE, self.cfg.latency.quality()));
        self.push(if voice { Command::Voice(chain) } else { Command::Space(chain) });
    }

    fn load(&mut self, voice: bool, (list, gain): (Vec<Resolved>, f32)) {
        let slot = if voice { &mut self.voice } else { &mut self.space };
        let old = std::mem::replace(slot, Loaded { list: list.clone(), gain });
        let same = old.list.len() == list.len() && old.list.iter().zip(&list).all(|(a, b)| a.stage == b.stage);
        if !same || list.is_empty() {
            self.send_chain(voice);
            return;
        }
        // Same structure: glide the parameters instead of crossfading to a new chain.
        for (i, (a, b)) in old.list.iter().zip(&list).enumerate() {
            for (k, (x, y)) in a.values.iter().zip(&b.values).enumerate() {
                if x != y {
                    let (stage, param, value) = (i as u8, k as u8, *y);
                    self.push(if voice {
                        Command::VoiceParam { stage, param, value }
                    } else {
                        Command::SpaceParam { stage, param, value }
                    });
                }
            }
        }
        if old.gain != gain {
            self.push(if voice { Command::VoiceGain(gain) } else { Command::SpaceGain(gain) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goertzel_reads_amplitude() {
        let x: Vec<f32> = (0..4800).map(|i| 0.05 * (std::f32::consts::TAU * 1733.0 * i as f32 / 48_000.0).sin()).collect();
        assert!((amplitude(&x, 1733.0, 48_000.0) - 0.05).abs() < 0.002);
        assert!(amplitude(&x, 2741.0, 48_000.0) < 1e-4);
    }

    #[test]
    fn config_survives_nonsense() {
        let c = EngineConfig { trim_db: f32::NAN, output_db: 900.0, monitor_level: -3.0, ..Default::default() }.sanitized();
        assert_eq!((c.trim_db, c.output_db, c.monitor_level), (0.0, 12.0, 0.0));
        let c: EngineConfig = serde_json::from_str(r#"{"latency":"low","unknown":1}"#).unwrap();
        assert_eq!(c.latency, LatencyMode::Low);
    }

    #[test]
    fn named_devices_are_never_swapped_for_others() {
        let d = |id: &str, name: &str, def| DeviceInfo {
            id: id.into(),
            name: name.into(),
            is_default: def,
            virtual_route: None,
            capture: None,
            loopback: false,
            managed: false,
        };
        let list = [d("1", "Mic A", true), d("2", "Mic B", false), d("3", "Twin", false), d("4", "Twin", false)];
        let want = |id: &str, name: &str| Some(DeviceRef { id: id.into(), name: name.into() });
        assert_eq!(resolve(&list, &None).unwrap().id, "1");
        assert_eq!(resolve(&list, &want("2", "whatever")).unwrap().id, "2");
        assert_eq!(resolve(&list, &want("old", "Mic B")).unwrap().id, "2", "driver reinstalled");
        assert!(resolve(&list, &want("old", "Twin")).is_none(), "ambiguous");
        assert!(resolve(&list, &want("9", "Mic C")).is_none());
    }
}
