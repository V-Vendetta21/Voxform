//! Device discovery and stream construction on top of cpal.

#[cfg(target_os = "linux")]
use crate::pulse;
use crate::{
    core::{Core, MonitorTap, Shared},
    engine::{Channel, DeviceRef, Reason},
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig,
};
use rtrb::Producer;
use serde::Serialize;
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{atomic::Ordering::Relaxed, Arc},
    time::Instant,
};
use voxform_platform as platform;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    /// Outputs: the virtual cable product this endpoint belongs to.
    pub virtual_route: Option<&'static str>,
    /// Outputs: the recording endpoint other applications should select.
    pub capture: Option<String>,
    /// Inputs: the far end of a cable or a monitor of an output rather than a real microphone.
    pub loopback: bool,
    /// Created by Voxform.
    pub managed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DeviceList {
    pub inputs: Vec<DeviceInfo>,
    pub outputs: Vec<DeviceInfo>,
}

pub(crate) struct Host(cpal::Host);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    In,
    Out,
}

pub(crate) struct Opened {
    /// Dropping the stream closes the device.
    pub _stream: Box<dyn std::any::Any>,
    pub id: String,
    pub name: String,
    pub rate: u32,
}

pub(crate) type Failure = (Reason, String);

fn failure(e: cpal::Error) -> Failure {
    let reason = match e.kind() {
        ErrorKind::DeviceBusy => Reason::Busy,
        ErrorKind::PermissionDenied => Reason::Denied,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Reason::NotFound,
        ErrorKind::UnsupportedConfig | ErrorKind::UnsupportedOperation => Reason::Unsupported,
        // cpal does not tell this one apart: E_ACCESSDENIED, which is how Windows says that its
        // privacy settings keep desktop applications away from the microphone.
        _ if e.to_string().contains("(os error -2147024891)") => Reason::Denied,
        _ => Reason::Failed,
    };
    (reason, e.to_string())
}

/// Stream errors that end a stream, reported off the audio path.
pub(crate) type OnError = Box<dyn FnMut(Failure) + Send>;

fn error_handler(shared: Arc<Shared>, mut report: OnError) -> impl FnMut(cpal::Error) + Send + 'static {
    move |e| match e.kind() {
        ErrorKind::Xrun => {
            shared.gaps.fetch_add(1, Relaxed);
        }
        // Normal priority still works; it is only less robust under load.
        ErrorKind::RealtimeDenied => {}
        _ => report(failure(e)),
    }
}

/// Decaying filters otherwise spend their silence in denormal numbers, which are very slow on x86.
#[inline]
fn flush_denormals() {
    #[cfg(target_arch = "x86_64")]
    #[allow(deprecated)]
    // SAFETY: only sets the flush-to-zero and denormals-are-zero bits of this thread's MXCSR.
    unsafe {
        use std::arch::x86_64::*;
        _mm_setcsr(_mm_getcsr() | 0x8040);
    }
}

impl Host {
    pub fn open() -> Self {
        Self(cpal::default_host())
    }

    /// Reconnects, but only to the same kind of sound system. While PulseAudio restarts, cpal
    /// would otherwise settle for bare ALSA and never look back.
    pub fn reopen(&self) -> Option<Self> {
        let new = Self::open();
        (new.0.id() == self.0.id()).then_some(new)
    }

    fn all(&self, dir: Dir) -> Vec<(cpal::Device, String, String)> {
        let list: Vec<cpal::Device> = match dir {
            Dir::In => self.0.input_devices().map(|d| d.collect()).unwrap_or_default(),
            Dir::Out => self.0.output_devices().map(|d| d.collect()).unwrap_or_default(),
        };
        list.into_iter()
            .filter_map(|d| {
                let id = d.id().ok()?.to_string();
                let name = d.description().ok()?.name().trim().to_string();
                Some((d, id, name))
            })
            .collect()
    }

    pub fn list(&self) -> DeviceList {
        let def = |d: Option<cpal::Device>| d.and_then(|d| d.id().ok()).map(|i| i.to_string());
        let (din, dout) = (def(self.0.default_input_device()), def(self.0.default_output_device()));
        let ins = self.all(Dir::In);
        let outs = self.all(Dir::Out);
        let in_names: Vec<&str> = ins.iter().map(|d| d.2.as_str()).collect();
        let mut out = DeviceList::default();
        for (_, id, name) in &outs {
            let v = platform::classify(name);
            out.outputs.push(DeviceInfo {
                is_default: Some(id) == dout.as_ref(),
                virtual_route: v.as_ref().map(|v| v.product),
                capture: v.as_ref().and_then(|v| v.capture_among(in_names.iter().copied())).map(str::to_string),
                loopback: false,
                managed: v.is_some_and(|v| v.managed),
                id: id.clone(),
                name: name.clone(),
            });
        }
        for (_, id, name) in &ins {
            out.inputs.push(DeviceInfo {
                is_default: Some(id) == din.as_ref(),
                virtual_route: None,
                capture: None,
                loopback: platform::is_virtual_capture(name),
                managed: name == platform::MANAGED_SOURCE_LABEL,
                id: id.clone(),
                name: name.clone(),
            });
        }
        out
    }

    fn device(&self, dir: Dir, id: &str) -> Option<cpal::Device> {
        self.all(dir).into_iter().find(|(_, i, _)| i == id).map(|d| d.0)
    }

    /// Tries the requested buffer first and falls back to whatever the driver prefers.
    fn with_buffer(
        cfg: &SupportedStreamConfig,
        ms: f32,
        mut build: impl FnMut(StreamConfig) -> Result<cpal::Stream, cpal::Error>,
    ) -> Result<cpal::Stream, Failure> {
        let mut c = cfg.config();
        c.buffer_size = BufferSize::Fixed((c.sample_rate as f32 * ms / 1000.0).round() as u32);
        let first = build(c);
        let s = match first {
            Ok(s) => s,
            Err(e) if matches!(e.kind(), ErrorKind::UnsupportedConfig | ErrorKind::InvalidInput | ErrorKind::BackendError) => {
                c.buffer_size = BufferSize::Default;
                build(c).map_err(failure)?
            }
            Err(e) => return Err(failure(e)),
        };
        s.play().map_err(failure)?;
        Ok(s)
    }

    /// Opens a microphone that writes mono samples at its own rate into `ring(rate)`.
    pub fn open_input(
        &self,
        dev: &DeviceInfo,
        ms: f32,
        channel: Channel,
        shared: &Arc<Shared>,
        ring: &mut dyn FnMut(u32) -> Producer<f32>,
        on_error: &dyn Fn() -> OnError,
    ) -> Result<Opened, Failure> {
        #[cfg(target_os = "linux")]
        if self.0.id() == cpal::HostId::PulseAudio {
            let source = pulse::Device::find(&dev.id, true)?;
            let rate = source.rate();
            shared.mic.reset();
            let mut feed = MicFeed { tx: ring(rate), sh: shared.clone(), ch: source.channels(), pick: channel };
            let stream = source.record(ms, move |data, lag| feed.write(data, lag), on_error())?;
            return Ok(Opened { _stream: Box::new(stream), id: dev.id.clone(), name: dev.name.clone(), rate });
        }
        let d = self.device(Dir::In, &dev.id).ok_or((Reason::NotFound, String::new()))?;
        let cfg = d.default_input_config().map_err(failure)?;
        let rate = cfg.sample_rate();
        shared.mic.reset();
        let stream = Self::with_buffer(&cfg, ms, |c| {
            let (sh, tx, err) = (shared.clone(), ring(rate), error_handler(shared.clone(), on_error()));
            macro_rules! go {
                ($($f:ident => $t:ty),*) => {
                    match cfg.sample_format() {
                        $(SampleFormat::$f => d.build_input_stream::<$t, _, _>(c, input_callback::<$t>(tx, sh, c.channels as usize, channel), err, None),)*
                        f => Err(cpal::Error::with_message(ErrorKind::UnsupportedConfig, format!("sample format {f}"))),
                    }
                };
            }
            go!(F32 => f32, I16 => i16, I24 => cpal::I24, I32 => i32, U8 => u8, U16 => u16, I8 => i8, F64 => f64)
        })?;
        Ok(Opened { _stream: Box::new(stream), id: dev.id.clone(), name: dev.name.clone(), rate })
    }

    /// Opens an output and hands it a renderer built for the device's rate.
    pub fn open_output(
        &self,
        dev: &DeviceInfo,
        ms: f32,
        shared: &Arc<Shared>,
        make: &mut dyn FnMut(u32) -> Source,
        on_error: &dyn Fn() -> OnError,
    ) -> Result<Opened, Failure> {
        #[cfg(target_os = "linux")]
        if self.0.id() == cpal::HostId::PulseAudio {
            let sink = pulse::Device::find(&dev.id, false)?;
            let (rate, ch) = (sink.rate(), sink.channels());
            let mut out = OutFeed { src: make(rate), sh: shared.clone(), ch, rate, dead: false };
            let stream = sink.play(ms, move |data, lead| out.fill(data, lead), on_error())?;
            return Ok(Opened { _stream: Box::new(stream), id: dev.id.clone(), name: dev.name.clone(), rate });
        }
        let d = self.device(Dir::Out, &dev.id).ok_or((Reason::NotFound, String::new()))?;
        let cfg = d.default_output_config().map_err(failure)?;
        let rate = cfg.sample_rate();
        let stream = Self::with_buffer(&cfg, ms, |c| {
            let (sh, src, err) = (shared.clone(), make(rate), error_handler(shared.clone(), on_error()));
            macro_rules! go {
                ($($f:ident => $t:ty),*) => {
                    match cfg.sample_format() {
                        $(SampleFormat::$f => d.build_output_stream::<$t, _, _>(c, output_callback::<$t>(src, sh, c.channels as usize, rate), err, None),)*
                        f => Err(cpal::Error::with_message(ErrorKind::UnsupportedConfig, format!("sample format {f}"))),
                    }
                };
            }
            go!(F32 => f32, I16 => i16, I24 => cpal::I24, I32 => i32, U8 => u8, U16 => u16, I8 => i8, F64 => f64)
        })?;
        Ok(Opened { _stream: Box::new(stream), id: dev.id.clone(), name: dev.name.clone(), rate })
    }
}

/// Finds the device a setting refers to. A named device is never replaced by another one.
pub(crate) fn resolve<'a>(list: &'a [DeviceInfo], want: &Option<DeviceRef>) -> Option<&'a DeviceInfo> {
    match want {
        None => list.iter().find(|d| d.is_default),
        // Reinstalling a driver changes ids but not names.
        Some(w) => list.iter().find(|d| d.id == w.id).or_else(|| {
            let mut same = list.iter().filter(|d| !w.name.is_empty() && d.name == w.name);
            same.next().filter(|_| same.next().is_none())
        }),
    }
}

/// Turns blocks of a microphone into mono samples for the core.
struct MicFeed {
    tx: Producer<f32>,
    sh: Arc<Shared>,
    ch: usize,
    pick: Channel,
}

impl MicFeed {
    fn write<T>(&mut self, data: &[T], lag: f32)
    where
        T: SizedSample,
        f32: FromSample<T>,
    {
        let ch = self.ch.max(1);
        let mut peak = 0.0f32;
        for f in data.chunks_exact(ch) {
            let at = |i: usize| f32::from_sample_(f[i.min(ch - 1)]);
            let x = match self.pick {
                Channel::Left => at(0),
                Channel::Right => at(1),
                Channel::Mix if ch == 1 => at(0),
                // Only the first pair: interfaces with many inputs would otherwise be far too quiet.
                Channel::Mix => (at(0) + at(1)) * 0.5,
            };
            peak = peak.max(x.abs());
            // Nobody reading means no output is open; dropping is right then.
            let _ = self.tx.push(x);
        }
        self.sh.mic_peak.raise(peak);
        self.sh.capture_ms.set(lag.min(500.0));
        self.sh.mic.wrote(self.sh.epoch, data.len() / ch);
    }
}

fn input_callback<T>(
    tx: Producer<f32>,
    sh: Arc<Shared>,
    ch: usize,
    pick: Channel,
) -> impl FnMut(&[T], &cpal::InputCallbackInfo) + Send + 'static
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let mut feed = MicFeed { tx, sh, ch, pick };
    move |data, info| {
        let t = info.timestamp();
        feed.write(data, t.callback.saturating_duration_since(t.capture).as_secs_f32() * 1000.0);
    }
}

pub(crate) enum Source {
    Core(Box<Core>),
    Tap(Box<MonitorTap>),
}

/// Fills blocks of an output from the core or the monitor buffer.
struct OutFeed {
    src: Source,
    sh: Arc<Shared>,
    ch: usize,
    rate: u32,
    dead: bool,
}

impl OutFeed {
    fn fill<T>(&mut self, data: &mut [T], lead: f32)
    where
        T: SizedSample + FromSample<f32>,
    {
        flush_denormals();
        let started = Instant::now();
        let ch = self.ch.max(1);
        let frames = data.len() / ch;
        let ok = !self.dead
            && catch_unwind(AssertUnwindSafe(|| {
                let put = |f: &mut [T], x: f32| {
                    // Mono to the front pair; surround channels stay silent.
                    for (i, s) in f.iter_mut().enumerate() {
                        *s = T::from_sample_(if i < 2 { x } else { 0.0 });
                    }
                };
                match &mut self.src {
                    Source::Core(c) => {
                        c.begin(frames);
                        data.chunks_exact_mut(ch).for_each(|f| put(f, c.sample()));
                        c.end(started.elapsed().as_secs_f32() * self.rate as f32 / frames.max(1) as f32);
                    }
                    Source::Tap(t) => {
                        t.begin(frames);
                        data.chunks_exact_mut(ch).for_each(|f| put(f, t.sample()));
                    }
                }
            }))
            .is_ok();
        if !ok {
            self.dead = true;
            data.iter_mut().for_each(|s| *s = T::EQUILIBRIUM);
        }
        match &self.src {
            Source::Core(_) => {
                if self.dead {
                    self.sh.panicked.store(true, Relaxed);
                }
                self.sh.playback_ms.set(lead.min(500.0));
                self.sh.out.wrote(self.sh.epoch, frames);
            }
            Source::Tap(_) => self.sh.mon_out.wrote(self.sh.epoch, frames),
        }
    }
}

fn output_callback<T>(
    src: Source,
    sh: Arc<Shared>,
    ch: usize,
    rate: u32,
) -> impl FnMut(&mut [T], &cpal::OutputCallbackInfo) + Send + 'static
where
    T: SizedSample + FromSample<f32>,
{
    let mut out = OutFeed { src, sh, ch, rate, dead: false };
    move |data, info| {
        let t = info.timestamp();
        out.fill(data, t.playback.saturating_duration_since(t.callback).as_secs_f32() * 1000.0);
    }
}
