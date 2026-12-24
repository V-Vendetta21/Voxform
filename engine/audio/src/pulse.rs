//! Streams on PulseAudio and PipeWire that stay with their device.
//!
//! When a device disappears, the sound server moves its streams to the default one. For a voice
//! changer that is dangerous: unplug the headset, and the microphone of the laptop is on air, or the
//! loudspeakers play what the headphones should. A stream can forbid that when it is created, but
//! cpal has no way to ask for it.

use crate::{
    engine::Reason,
    io::{Failure, OnError},
};
use futures::executor::block_on;
use pulseaudio::{
    protocol::{
        stream::{BufferAttr, StreamFlags},
        ChannelMap, PlaybackStreamParams, ProtocolError, PulseError, RecordStreamParams, SampleFormat, SampleSpec,
    },
    AsPlaybackSource, Client, ClientError, PlaybackStream, RecordStream,
};
use std::{
    ffi::CString,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

fn failure(e: ClientError) -> Failure {
    let reason = match &e {
        ClientError::ServerUnavailable | ClientError::Disconnected => Reason::NotFound,
        ClientError::ServerError(p) | ClientError::Protocol(ProtocolError::ServerError(p)) => match p {
            PulseError::NoEntity => Reason::NotFound,
            PulseError::AccessDenied => Reason::Denied,
            _ => Reason::Failed,
        },
        _ => Reason::Failed,
    };
    (reason, e.to_string())
}

/// A device that exists right now.
pub(crate) struct Device {
    client: Client,
    index: u32,
    spec: SampleSpec,
    map: ChannelMap,
}

/// What the callback and the thread beside it share.
#[derive(Default)]
struct Shared {
    closing: AtomicBool,
    /// How long sound needs between the device and the callback, in microseconds.
    delay: AtomicU64,
}

impl Shared {
    fn ms(&self) -> f32 {
        self.delay.load(Relaxed) as f32 / 1000.0
    }
}

/// An open stream. Dropping it closes the device.
pub(crate) struct Stream<S> {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    _stream: S,
}

impl Device {
    /// `id` as cpal writes it, for example `pulseaudio:alsa_input.usb`. Every stream has its own
    /// connection.
    pub fn find(id: &str, input: bool) -> Result<Self, Failure> {
        let missing = || (Reason::NotFound, String::new());
        let name = CString::new(id.split_once(':').ok_or_else(missing)?.1).map_err(|_| missing())?;
        let client = Client::from_env(CString::new(format!("voxform-{}", std::process::id())).unwrap_or_default()).map_err(failure)?;
        let (index, spec, map) = if input {
            let i = block_on(client.source_info_by_name(name)).map_err(failure)?;
            (i.index, i.sample_spec, i.channel_map)
        } else {
            let i = block_on(client.sink_info_by_name(name)).map_err(failure)?;
            (i.index, i.sample_spec, i.channel_map)
        };
        Ok(Self { client, index, spec: SampleSpec { format: SampleFormat::Float32Le, ..spec }, map })
    }

    pub fn rate(&self) -> u32 {
        self.spec.sample_rate
    }

    pub fn channels(&self) -> usize {
        self.spec.channels as usize
    }

    /// Bytes of a block of `ms` milliseconds.
    fn block(&self, ms: f32) -> u32 {
        (self.spec.sample_rate as f32 * ms / 1000.0).round() as u32 * self.spec.channels as u32 * 4
    }

    fn flags() -> StreamFlags {
        StreamFlags { no_move: true, start_corked: true, adjust_latency: true, ..Default::default() }
    }

    /// Records. `heard` gets interleaved samples and the age of the sound in milliseconds.
    pub fn record(
        self,
        ms: f32,
        mut heard: impl FnMut(&[f32], f32) + Send + 'static,
        lost: OnError,
    ) -> Result<Stream<RecordStream>, Failure> {
        let block = self.block(ms);
        let shared = Arc::new(Shared::default());
        let sh = shared.clone();
        let mut samples = Vec::with_capacity(block as usize);
        let callback = move |bytes: &[u8]| {
            samples.clear();
            samples.extend(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
            heard(&samples, sh.ms());
        };
        let params = RecordStreamParams {
            sample_spec: self.spec,
            channel_map: self.map,
            source_index: Some(self.index),
            buffer_attr: BufferAttr { max_length: block, fragment_size: block, ..Default::default() },
            flags: Self::flags(),
            ..Default::default()
        };
        let stream = block_on(self.client.create_record_stream(params, callback)).map_err(failure)?;
        block_on(stream.uncork()).map_err(failure)?;
        let s = stream.clone();
        let ask = move || block_on(s.timing_info()).map(|t| (t.source_usec, t.write_offset - t.read_offset));
        Ok(Stream::watch(stream, shared, self.spec, ask, lost))
    }

    /// Plays. `fill` gets a block to overwrite and the time until it is heard in milliseconds.
    pub fn play(
        self,
        ms: f32,
        mut fill: impl FnMut(&mut [f32], f32) + Send + 'static,
        lost: OnError,
    ) -> Result<Stream<PlaybackStream>, Failure> {
        let block = self.block(ms);
        let shared = Arc::new(Shared::default());
        let sh = shared.clone();
        // As much as the server may ask for at once, always whole frames.
        let mut samples = vec![0.0; block as usize / 2];
        let callback = move |bytes: &mut [u8]| {
            let bytes = bytes.as_chunks_mut::<4>().0;
            let n = bytes.len().min(samples.len());
            // Asked at any moment the buffer is one and a half blocks full, but now it is one block.
            fill(&mut samples[..n], (sh.ms() - ms / 2.0).max(0.0));
            bytes.iter_mut().zip(&samples[..n]).for_each(|(b, s)| *b = s.to_le_bytes());
            n * 4
        };
        let params = PlaybackStreamParams {
            sample_spec: self.spec,
            channel_map: self.map,
            sink_index: Some(self.index),
            buffer_attr: BufferAttr {
                max_length: 2 * block,
                target_length: 2 * block,
                minimum_request_length: block,
                ..Default::default()
            },
            flags: Self::flags(),
            ..Default::default()
        };
        let stream = block_on(self.client.create_playback_stream(params, callback.as_playback_source())).map_err(failure)?;
        block_on(stream.uncork()).map_err(failure)?;
        let s = stream.clone();
        let ask = move || block_on(s.timing_info()).map(|t| (t.sink_usec, t.write_offset - t.read_offset));
        Ok(Stream::watch(stream, shared, self.spec, ask, lost))
    }
}

impl<S> Stream<S> {
    /// Keeps the delay up to date and notices when the server ends the stream.
    fn watch(
        stream: S,
        shared: Arc<Shared>,
        spec: SampleSpec,
        ask: impl Fn() -> Result<(u64, i64), ClientError> + Send + 'static,
        mut lost: OnError,
    ) -> Self {
        let per_second = (spec.sample_rate as u64 * spec.channels as u64 * 4).max(1);
        let sh = shared.clone();
        let thread = std::thread::spawn(move || {
            let mut mean = None;
            while !sh.closing.load(Relaxed) {
                match ask() {
                    Ok((device, queued)) => {
                        let now = (device + queued.max(0) as u64 * 1_000_000 / per_second) as f32;
                        let m = mean.map_or(now, |m: f32| m + (now - m) * 0.1);
                        mean = Some(m);
                        sh.delay.store(m as u64, Relaxed);
                    }
                    // A stream that must not move ends together with its device.
                    Err(e) => {
                        if !sh.closing.load(Relaxed) {
                            lost(failure(e));
                        }
                        return;
                    }
                }
                // Not a multiple of a block: the answers have to fall on every phase of it.
                std::thread::park_timeout(Duration::from_millis(37));
            }
        });
        Self { shared, thread: Some(thread), _stream: stream }
    }
}

impl<S> Drop for Stream<S> {
    fn drop(&mut self) {
        self.shared.closing.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }
}
