//! The desktop engine for an AudioWorklet: the same signal graph, the same presets.
//!
//! The interface is plain C, so that no generated glue has to run on the audio thread. The page
//! writes text and samples into buffers owned by [`Demo`] and calls functions with their length.
//!
//! # Safety
//!
//! Every function takes the pointer that [`vf_new`] returned, and must be called on the thread that
//! called it. Lengths may be anything: they are checked.

// The one contract of all functions is written down above.
#![allow(clippy::missing_safety_doc)]

use voxform_dsp::{preset::Resolved, trace, util::MAX_BLOCK, Chain, Command, Kind, LiveGraph, Preset, Quality};

/// Samples per call. An AudioWorklet asks for 128 at a time.
const FRAMES: usize = 1024;
const TEXT: usize = 256 * 1024;

pub struct Demo {
    graph: LiveGraph,
    library: Vec<Preset>,
    /// What the graph plays, to glide between settings of the same structure.
    voice: Vec<Resolved>,
    input: Vec<f32>,
    output: Vec<f32>,
    monitor: Vec<f32>,
    text: Vec<u8>,
}

impl Demo {
    fn find(&self, len: usize) -> Option<&Preset> {
        let id = std::str::from_utf8(self.text.get(..len)?).ok()?;
        self.library.iter().find(|p| p.id == id)
    }

    fn free_old(&mut self) {
        while self.graph.take_garbage().is_some() {}
    }

    fn play(&mut self, list: Vec<Resolved>, gain: f32) {
        let same = !list.is_empty() && list.len() == self.voice.len() && list.iter().zip(&self.voice).all(|(a, b)| a.stage == b.stage);
        if same {
            for (i, (a, b)) in list.iter().zip(&self.voice).enumerate() {
                for (k, (x, y)) in a.values.iter().zip(&b.values).enumerate() {
                    if x != y {
                        self.graph.apply(Command::VoiceParam { stage: i as u8, param: k as u8, value: *x });
                    }
                }
            }
            self.graph.apply(Command::VoiceGain(gain));
        } else {
            let chain = Chain::from_resolved(&list, gain, self.graph.sample_rate(), Quality::Balanced);
            self.graph.apply(Command::Voice(Box::new(chain)));
        }
        self.voice = list;
    }
}

unsafe fn demo<'a>(d: *mut Demo) -> &'a mut Demo {
    &mut *d
}

#[no_mangle]
pub extern "C" fn vf_new(sample_rate: f32) -> *mut Demo {
    let sr = if sample_rate.is_finite() { sample_rate.clamp(8_000.0, 192_000.0) } else { 48_000.0 };
    Box::into_raw(Box::new(Demo {
        graph: LiveGraph::new(sr),
        library: voxform_dsp::library::bundled(),
        voice: vec![],
        input: vec![0.0; FRAMES],
        output: vec![0.0; FRAMES],
        monitor: vec![0.0; FRAMES],
        text: vec![0; TEXT],
    }))
}

#[no_mangle]
pub unsafe extern "C" fn vf_input(d: *mut Demo) -> *mut f32 {
    demo(d).input.as_mut_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn vf_output(d: *mut Demo) -> *const f32 {
    demo(d).output.as_ptr()
}
#[no_mangle]
pub unsafe extern "C" fn vf_text(d: *mut Demo) -> *mut u8 {
    demo(d).text.as_mut_ptr()
}

/// Plays the voice whose id is in the text buffer, or the plain signal for an empty id.
/// `age` matters for Timeline presets only. Returns 0 if there is no such voice.
#[no_mangle]
pub unsafe extern "C" fn vf_voice(d: *mut Demo, len: usize, age: f32) -> u32 {
    let d = demo(d);
    let (list, gain) = match d.find(len) {
        Some(p) if p.kind == Kind::Voice => (p.resolve(1.0), p.gain_db),
        Some(p) if p.kind == Kind::Timeline => {
            let p = p.at_age(age.clamp(10.0, 100.0));
            (p.resolve(1.0), p.gain_db)
        }
        None if len == 0 => (vec![], 0.0),
        _ => return 0,
    };
    d.play(list, gain);
    1
}

/// The same for soundspaces.
#[no_mangle]
pub unsafe extern "C" fn vf_space(d: *mut Demo, len: usize) -> u32 {
    let d = demo(d);
    let sr = d.graph.sample_rate();
    let chain = match d.find(len) {
        Some(p) if p.kind == Kind::Soundspace => Chain::from_preset(p, 1.0, sr, Quality::Balanced),
        None if len == 0 => Chain::empty(sr),
        _ => return 0,
    };
    d.graph.apply(Command::Space(Box::new(chain)));
    1
}

#[no_mangle]
pub unsafe extern "C" fn vf_bypass(d: *mut Demo, on: u32) {
    demo(d).graph.apply(Command::Bypass(on != 0));
}

/// Processes `n` samples from the input to the output buffer and returns how many were processed.
#[no_mangle]
pub unsafe extern "C" fn vf_process(d: *mut Demo, n: usize) -> usize {
    let d = demo(d);
    let n = n.min(FRAMES);
    d.graph.process(&d.input[..n], &mut d.output[..n], &mut d.monitor[..n]);
    d.free_old();
    n
}

/// Processing delay in samples.
#[no_mangle]
pub unsafe extern "C" fn vf_latency(d: *mut Demo) -> usize {
    demo(d).graph.latency()
}

/// Writes the library as JSON into the text buffer and returns its length, or 0 if it does not fit.
/// Used when the site is built, not by visitors.
#[no_mangle]
pub unsafe extern "C" fn vf_library(d: *mut Demo) -> usize {
    let d = demo(d);
    let presets: Vec<_> = d
        .library
        .iter()
        .filter(|p| p.kind != Kind::Timeline)
        .map(|p| {
            serde_json::json!({
                "id": p.id, "version": p.version, "kind": p.kind, "name": p.name, "description": p.description,
                "category": p.category, "tags": p.tags, "stages": p.chain.iter().map(|s| &s.stage).collect::<Vec<_>>(),
                "trace": trace::trace(p),
            })
        })
        .collect();
    let timeline = d.library.iter().find(|p| p.kind == Kind::Timeline).map(trace::timeline);
    let plain = d.library.iter().find(|p| p.id == "core.transparent").map(trace::trace);
    let json = serde_json::json!({ "engine": env!("CARGO_PKG_VERSION"), "block": MAX_BLOCK, "plain": plain, "presets": presets, "timeline": timeline }).to_string();
    if json.len() > d.text.len() {
        return 0;
    }
    d.text[..json.len()].copy_from_slice(json.as_bytes());
    json.len()
}
