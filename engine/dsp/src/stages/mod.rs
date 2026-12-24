//! Processing stages and the tables that describe their parameters.
//!
//! The tables below are the single source of truth: the engine, the preset validator, the JSON
//! schema, the Voice Lab controls and the documentation are all generated from them.

use serde::Serialize;

pub mod dirt;
pub mod space;
pub mod tone;
pub mod vocoder;
pub mod voice;

/// A real-time audio processor.
///
/// `process` runs on the audio callback: it must not allocate, lock, block or log.
pub trait Stage: Send {
    /// Sets the target of parameter `index`; the stage smooths towards it.
    fn set(&mut self, index: usize, value: f32);
    /// Processes at most [`crate::util::MAX_BLOCK`] samples in place.
    fn process(&mut self, buf: &mut [f32]);
    /// Added delay in samples.
    fn latency(&self) -> usize {
        0
    }
    fn reset(&mut self);
}

/// Trades the lowest voice the pitch tracker can follow against latency.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Low,
    #[default]
    Balanced,
    High,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase", tag = "type", content = "options")]
pub enum Curve {
    Linear,
    /// Perceptually even steps for frequencies and times.
    Log,
    Choice(&'static [&'static str]),
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct ParamSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// Value at which the parameter has no effect. The intensity control moves values towards
    /// this point; parameters without one (frequencies, choices) are left alone.
    pub neutral: Option<f32>,
    pub curve: Curve,
    pub help: &'static str,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct StageSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub summary: &'static str,
    pub params: &'static [ParamSpec],
}

#[allow(clippy::too_many_arguments)]
const fn p(
    id: &'static str,
    label: &'static str,
    unit: &'static str,
    min: f32,
    max: f32,
    default: f32,
    neutral: Option<f32>,
    curve: Curve,
    help: &'static str,
) -> ParamSpec {
    ParamSpec { id, label, unit, min, max, default, neutral, curve, help }
}

use Curve::{Choice, Linear as Lin, Log};

pub const STAGES: &[StageSpec] = &[
    StageSpec {
        id: "voice",
        label: "Voice",
        summary: "Pitch-synchronous engine: moves pitch and resonance independently, one glottal cycle at a time.",
        params: &[
            p("pitch", "Pitch", "st", -24.0, 24.0, 0.0, Some(0.0), Lin, "How high or low the voice is, in semitones."),
            p(
                "formant",
                "Formant",
                "st",
                -12.0,
                12.0,
                0.0,
                Some(0.0),
                Lin,
                "Apparent size of the speaker. Down sounds larger, up sounds smaller.",
            ),
            p(
                "intonation",
                "Intonation",
                "×",
                0.0,
                2.0,
                1.0,
                Some(1.0),
                Lin,
                "Melody of speech. 0 flattens it, 2 doubles every rise and fall.",
            ),
            p("monotone", "Monotone", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Pulls the pitch onto one fixed note."),
            p("note", "Note", "Hz", 40.0, 440.0, 110.0, None, Log, "The note used by Monotone."),
            p("jitter", "Jitter", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Random timing of each vocal cycle. Roughness and age."),
            p("shimmer", "Shimmer", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Random loudness of each vocal cycle."),
            p("tremor", "Tremor", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Slow, uneven wavering of pitch."),
            p("tremor_rate", "Tremor rate", "Hz", 1.0, 12.0, 5.0, None, Lin, "Speed of the wavering."),
            p("fry", "Fry", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Weakens every second vocal cycle for a creaky, gravelly tone."),
            p("a_pitch", "Layer A pitch", "st", -24.0, 24.0, -12.0, None, Lin, "Pitch of the first extra voice, relative to the main one."),
            p("a_level", "Layer A level", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Loudness of the first extra voice."),
            p("b_pitch", "Layer B pitch", "st", -24.0, 24.0, 7.0, None, Lin, "Pitch of the second extra voice, relative to the main one."),
            p("b_level", "Layer B level", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Loudness of the second extra voice."),
            p(
                "layer_formant",
                "Layer formant",
                "st",
                -12.0,
                12.0,
                0.0,
                None,
                Lin,
                "Resonance shift of the extra voices, relative to the main one.",
            ),
        ],
    },
    StageSpec {
        id: "eq",
        label: "EQ",
        summary: "Low shelf, one bell and high shelf.",
        params: &[
            p("low_hz", "Low corner", "Hz", 40.0, 600.0, 160.0, None, Log, "Everything below this is moved by Low gain."),
            p("low_db", "Low gain", "dB", -18.0, 18.0, 0.0, Some(0.0), Lin, "Body and weight."),
            p("mid_hz", "Mid centre", "Hz", 150.0, 8000.0, 1200.0, None, Log, "Centre of the bell."),
            p("mid_db", "Mid gain", "dB", -18.0, 18.0, 0.0, Some(0.0), Lin, "Boost or cut around the centre."),
            p("mid_q", "Mid width", "Q", 0.3, 8.0, 0.9, None, Log, "Higher is narrower."),
            p("high_hz", "High corner", "Hz", 1500.0, 14000.0, 6000.0, None, Log, "Everything above this is moved by High gain."),
            p("high_db", "High gain", "dB", -18.0, 18.0, 0.0, Some(0.0), Lin, "Air, brightness and sibilance."),
        ],
    },
    StageSpec {
        id: "filter",
        label: "Band filter",
        summary: "Steep high-pass and low-pass pair for radios, walls and water.",
        params: &[
            p("low_cut", "Low cut", "Hz", 20.0, 2000.0, 20.0, None, Log, "Removes everything below."),
            p("high_cut", "High cut", "Hz", 300.0, 20000.0, 20000.0, None, Log, "Removes everything above."),
            p("resonance", "Resonance", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Emphasis at both edges."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Balance between original and filtered sound."),
        ],
    },
    StageSpec {
        id: "resonator",
        label: "Resonator",
        summary: "Two tuned feedback combs: pipes, bottles, metal plates.",
        params: &[
            p("hz", "Tuning", "Hz", 40.0, 1500.0, 180.0, None, Log, "Pitch of the resonating body."),
            p("ratio", "Second body", "×", 1.0, 3.0, 1.5, None, Lin, "Tuning of the second comb relative to the first."),
            p("feedback", "Ring", "", 0.0, 0.97, 0.7, None, Lin, "How long the body keeps ringing."),
            p("damp", "Damping", "Hz", 500.0, 16000.0, 5000.0, None, Log, "High frequencies above this die away sooner."),
            p("mix", "Mix", "", 0.0, 1.0, 0.4, Some(0.0), Lin, "Balance between original and resonance."),
        ],
    },
    StageSpec {
        id: "drive",
        label: "Drive",
        summary: "Oversampled saturation with automatic level matching.",
        params: &[
            p("drive", "Drive", "dB", 0.0, 42.0, 12.0, Some(0.0), Lin, "How hard the signal is pushed."),
            p(
                "shape",
                "Shape",
                "",
                0.0,
                3.0,
                0.0,
                None,
                Choice(&["soft", "tube", "fold", "hard"]),
                "Soft is warm, tube is uneven, fold is buzzy, hard is harsh.",
            ),
            p("tone", "Tone", "Hz", 800.0, 18000.0, 9000.0, None, Log, "Rolls off fizz above this point."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Balance between clean and driven sound."),
        ],
    },
    StageSpec {
        id: "crush",
        label: "Crush",
        summary: "Lower bit depth and sample rate for digital grit.",
        params: &[
            p("bits", "Bits", "bit", 2.0, 16.0, 10.0, Some(16.0), Lin, "Fewer bits add graininess."),
            p("rate", "Sample rate", "Hz", 1000.0, 48000.0, 12000.0, None, Log, "Lower rates add metallic aliasing."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Balance between clean and crushed sound."),
        ],
    },
    StageSpec {
        id: "ring",
        label: "Ring / shift",
        summary: "Multiplies with an oscillator, or shifts every frequency by a fixed amount.",
        params: &[
            p(
                "mode",
                "Mode",
                "",
                0.0,
                1.0,
                0.0,
                None,
                Choice(&["ring", "shift"]),
                "Ring adds clangorous sidebands; shift moves all partials together.",
            ),
            p("hz", "Frequency", "Hz", 0.5, 2000.0, 60.0, None, Log, "Oscillator frequency or shift distance."),
            p("wobble", "Wobble", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "How much the frequency drifts."),
            p("wobble_rate", "Wobble rate", "Hz", 0.05, 12.0, 0.6, None, Log, "How fast it drifts."),
            p("mix", "Mix", "", 0.0, 1.0, 0.5, Some(0.0), Lin, "Balance between original and modulated sound."),
        ],
    },
    StageSpec {
        id: "tremolo",
        label: "Tremolo",
        summary: "Loudness modulation, from gentle pulse to failing connection.",
        params: &[
            p("rate", "Rate", "Hz", 0.1, 60.0, 6.0, None, Log, "Speed of the modulation."),
            p("depth", "Depth", "", 0.0, 1.0, 0.5, Some(0.0), Lin, "How far the level drops."),
            p("shape", "Shape", "", 0.0, 2.0, 0.0, None, Choice(&["sine", "square", "random"]), "Smooth, on/off or unpredictable."),
        ],
    },
    StageSpec {
        id: "glitch",
        label: "Glitch",
        summary: "Catches short slices of speech and repeats them.",
        params: &[
            p("rate", "Rate", "Hz", 0.5, 16.0, 4.0, None, Log, "How often a repeat may start."),
            p("chance", "Chance", "", 0.0, 1.0, 0.3, Some(0.0), Lin, "Probability of a repeat each time."),
            p("length", "Length", "ms", 10.0, 200.0, 60.0, None, Log, "Typical slice length."),
            p("reverse", "Reverse", "", 0.0, 1.0, 0.2, Some(0.0), Lin, "Probability that a slice plays backwards."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Level of the repeats."),
        ],
    },
    StageSpec {
        id: "vocoder",
        label: "Vocoder",
        summary: "Eighteen bands of speech imposed on a synthesizer or on noise.",
        params: &[
            p("carrier", "Carrier", "", 0.0, 2.0, 0.0, None, Choice(&["saw", "pulse", "noise"]), "The sound that is made to speak."),
            p("note", "Note", "Hz", 40.0, 440.0, 110.0, None, Log, "Pitch of the synthesizer."),
            p("spread", "Chord", "", 0.0, 1.0, 0.0, None, Lin, "From a detuned unison to an open chord."),
            p("noise", "Noise", "", 0.0, 1.0, 0.12, None, Lin, "Noise in the carrier; helps consonants."),
            p("smear", "Smear", "ms", 5.0, 250.0, 18.0, None, Log, "Longer values blur syllables together."),
            p("clarity", "Clarity", "", 0.0, 1.0, 0.35, None, Lin, "Lets original sibilants through."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Balance between original and vocoded voice."),
        ],
    },
    StageSpec {
        id: "breath",
        label: "Breath",
        summary: "Air that follows the shape of the voice, up to a full whisper.",
        params: &[
            p("amount", "Air", "", 0.0, 1.0, 0.25, Some(0.0), Lin, "Level of added breath."),
            p("tilt", "Tilt", "", -1.0, 1.0, 0.2, None, Lin, "Darker or brighter air."),
            p("whisper", "Whisper", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Fades out the voiced sound underneath."),
        ],
    },
    StageSpec {
        id: "chorus",
        label: "Chorus",
        summary: "Modulated copies for width, doubling or vibrato.",
        params: &[
            p("rate", "Rate", "Hz", 0.05, 10.0, 0.7, None, Log, "Speed of the movement."),
            p("depth", "Depth", "ms", 0.0, 12.0, 2.0, Some(0.0), Lin, "Amount of pitch movement."),
            p("delay", "Delay", "ms", 0.5, 30.0, 12.0, None, Log, "Distance between voice and copies."),
            p("feedback", "Feedback", "", 0.0, 0.9, 0.0, Some(0.0), Lin, "Turns the effect into a flanger."),
            p("voices", "Copies", "", 1.0, 4.0, 2.0, None, Lin, "Number of copies."),
            p("mix", "Mix", "", 0.0, 1.0, 0.4, Some(0.0), Lin, "Balance between voice and copies."),
        ],
    },
    StageSpec {
        id: "echo",
        label: "Echo",
        summary: "Repeats with tone control and tape wow.",
        params: &[
            p("time", "Time", "ms", 5.0, 1200.0, 260.0, None, Log, "Gap between repeats."),
            p("feedback", "Feedback", "", 0.0, 0.92, 0.35, None, Lin, "How many repeats."),
            p("tone", "Tone", "Hz", 500.0, 16000.0, 4500.0, None, Log, "Each repeat loses highs above this."),
            p("wow", "Wow", "", 0.0, 1.0, 0.0, Some(0.0), Lin, "Uneven tape speed."),
            p("mix", "Level", "", 0.0, 1.0, 0.3, Some(0.0), Lin, "Loudness of the repeats."),
        ],
    },
    StageSpec {
        id: "reverb",
        label: "Reverb",
        summary: "Algorithmic room with early reflections and a diffuse tail.",
        params: &[
            p("size", "Size", "", 0.0, 1.0, 0.5, None, Lin, "Distance between the walls."),
            p("decay", "Decay", "s", 0.1, 12.0, 1.6, None, Log, "Time for the tail to fade by 60 dB."),
            p("damp", "Damping", "Hz", 600.0, 18000.0, 6000.0, None, Log, "Lower means softer walls."),
            p("predelay", "Pre-delay", "ms", 0.0, 150.0, 12.0, None, Lin, "Silence before the room answers."),
            p("low_cut", "Low cut", "Hz", 20.0, 1000.0, 120.0, None, Log, "Keeps rumble out of the tail."),
            p("motion", "Motion", "", 0.0, 1.0, 0.2, Some(0.0), Lin, "Slow movement inside the tail."),
            p("early", "Early", "", 0.0, 1.0, 0.4, None, Lin, "Level of the first distinct reflections."),
            p("mix", "Mix", "", 0.0, 1.0, 0.25, Some(0.0), Lin, "At 0.5 voice and room are equally loud; beyond that the voice recedes."),
        ],
    },
    StageSpec {
        id: "compressor",
        label: "Compressor",
        summary: "Evens out loud and quiet passages.",
        params: &[
            p("threshold", "Threshold", "dB", -60.0, 0.0, -24.0, None, Lin, "Level above which gain is reduced."),
            p("ratio", "Ratio", ":1", 1.0, 20.0, 3.0, Some(1.0), Log, "Strength of the reduction."),
            p("attack", "Attack", "ms", 0.1, 100.0, 6.0, None, Log, "Reaction time."),
            p("release", "Release", "ms", 10.0, 1000.0, 120.0, None, Log, "Recovery time."),
            p("makeup", "Make-up", "dB", 0.0, 24.0, 4.0, Some(0.0), Lin, "Gain added afterwards."),
            p("mix", "Mix", "", 0.0, 1.0, 1.0, Some(0.0), Lin, "Blend with the uncompressed signal."),
        ],
    },
    StageSpec {
        id: "gate",
        label: "Gate",
        summary: "Quietens the gaps between words.",
        params: &[
            p("threshold", "Threshold", "dB", -80.0, -10.0, -48.0, None, Lin, "Sound below this is reduced."),
            p("range", "Range", "dB", 0.0, 80.0, 30.0, Some(0.0), Lin, "How far it is reduced."),
            p("hold", "Hold", "ms", 0.0, 500.0, 120.0, None, Lin, "Time to stay open after speech."),
            p("release", "Release", "ms", 5.0, 1000.0, 120.0, None, Log, "Closing time."),
        ],
    },
];

pub fn spec(id: &str) -> Option<&'static StageSpec> {
    STAGES.iter().find(|s| s.id == id)
}

impl StageSpec {
    pub fn index(&self, param: &str) -> Option<usize> {
        self.params.iter().position(|q| q.id == param)
    }
    pub fn defaults(&self) -> Vec<f32> {
        self.params.iter().map(|q| q.default).collect()
    }
}

/// Creates a stage. `values` must hold one value per entry in the stage's spec.
pub fn build(id: &str, sr: f32, quality: Quality, values: &[f32]) -> Option<Box<dyn Stage>> {
    let s = spec(id)?;
    if values.len() != s.params.len() {
        return None;
    }
    let v = values;
    Some(match id {
        "voice" => Box::new(voice::VoiceStage::new(sr, quality, v)),
        "eq" => Box::new(tone::Eq::new(sr, v)),
        "filter" => Box::new(tone::BandFilter::new(sr, v)),
        "resonator" => Box::new(tone::Resonator::new(sr, v)),
        "compressor" => Box::new(tone::Compressor::new(sr, v)),
        "gate" => Box::new(tone::Gate::new(sr, v)),
        "drive" => Box::new(dirt::Drive::new(sr, v)),
        "crush" => Box::new(dirt::Crush::new(sr, v)),
        "ring" => Box::new(dirt::Ring::new(sr, v)),
        "tremolo" => Box::new(dirt::Tremolo::new(sr, v)),
        "glitch" => Box::new(dirt::Glitch::new(sr, v)),
        "vocoder" => Box::new(vocoder::Vocoder::new(sr, v)),
        "breath" => Box::new(vocoder::Breath::new(sr, v)),
        "chorus" => Box::new(space::Chorus::new(sr, v)),
        "echo" => Box::new(space::Echo::new(sr, v)),
        "reverb" => Box::new(space::Reverb::new(sr, v)),
        _ => return None,
    })
}
