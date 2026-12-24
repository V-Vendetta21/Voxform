# Stages

Generated from the engine by `packages/preset-schema/docs.mjs`. Every value that is left out of a preset has the default shown here.

## Voice

`"stage": "voice"`: Pitch-synchronous engine: moves pitch and resonance independently, one glottal cycle at a time.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `pitch` | -24 to 24 st | 0 st | How high or low the voice is, in semitones. |
| `formant` | -12 to 12 st | 0 st | Apparent size of the speaker. Down sounds larger, up sounds smaller. |
| `intonation` | 0 to 2 × | 1 × | Melody of speech. 0 flattens it, 2 doubles every rise and fall. |
| `monotone` | 0 to 1 | 0 | Pulls the pitch onto one fixed note. |
| `note` | 40 to 440 Hz | 110 Hz | The note used by Monotone. |
| `jitter` | 0 to 1 | 0 | Random timing of each vocal cycle. Roughness and age. |
| `shimmer` | 0 to 1 | 0 | Random loudness of each vocal cycle. |
| `tremor` | 0 to 1 | 0 | Slow, uneven wavering of pitch. |
| `tremor_rate` | 1 to 12 Hz | 5 Hz | Speed of the wavering. |
| `fry` | 0 to 1 | 0 | Weakens every second vocal cycle for a creaky, gravelly tone. |
| `a_pitch` | -24 to 24 st | -12 st | Pitch of the first extra voice, relative to the main one. |
| `a_level` | 0 to 1 | 0 | Loudness of the first extra voice. |
| `b_pitch` | -24 to 24 st | 7 st | Pitch of the second extra voice, relative to the main one. |
| `b_level` | 0 to 1 | 0 | Loudness of the second extra voice. |
| `layer_formant` | -12 to 12 st | 0 st | Resonance shift of the extra voices, relative to the main one. |

## EQ

`"stage": "eq"`: Low shelf, one bell and high shelf.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `low_hz` | 40 to 600 Hz | 160 Hz | Everything below this is moved by Low gain. |
| `low_db` | -18 to 18 dB | 0 dB | Body and weight. |
| `mid_hz` | 150 to 8000 Hz | 1200 Hz | Centre of the bell. |
| `mid_db` | -18 to 18 dB | 0 dB | Boost or cut around the centre. |
| `mid_q` | 0.3 to 8 Q | 0.9 Q | Higher is narrower. |
| `high_hz` | 1500 to 14000 Hz | 6000 Hz | Everything above this is moved by High gain. |
| `high_db` | -18 to 18 dB | 0 dB | Air, brightness and sibilance. |

## Band filter

`"stage": "filter"`: Steep high-pass and low-pass pair for radios, walls and water.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `low_cut` | 20 to 2000 Hz | 20 Hz | Removes everything below. |
| `high_cut` | 300 to 20000 Hz | 20000 Hz | Removes everything above. |
| `resonance` | 0 to 1 | 0 | Emphasis at both edges. |
| `mix` | 0 to 1 | 1 | Balance between original and filtered sound. |

## Resonator

`"stage": "resonator"`: Two tuned feedback combs: pipes, bottles, metal plates.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `hz` | 40 to 1500 Hz | 180 Hz | Pitch of the resonating body. |
| `ratio` | 1 to 3 × | 1.5 × | Tuning of the second comb relative to the first. |
| `feedback` | 0 to 0.97 | 0.7 | How long the body keeps ringing. |
| `damp` | 500 to 16000 Hz | 5000 Hz | High frequencies above this die away sooner. |
| `mix` | 0 to 1 | 0.4 | Balance between original and resonance. |

## Drive

`"stage": "drive"`: Oversampled saturation with automatic level matching.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `drive` | 0 to 42 dB | 12 dB | How hard the signal is pushed. |
| `shape` | `"soft"`, `"tube"`, `"fold"`, `"hard"` | `"soft"` | Soft is warm, tube is uneven, fold is buzzy, hard is harsh. |
| `tone` | 800 to 18000 Hz | 9000 Hz | Rolls off fizz above this point. |
| `mix` | 0 to 1 | 1 | Balance between clean and driven sound. |

## Crush

`"stage": "crush"`: Lower bit depth and sample rate for digital grit.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `bits` | 2 to 16 bit | 10 bit | Fewer bits add graininess. |
| `rate` | 1000 to 48000 Hz | 12000 Hz | Lower rates add metallic aliasing. |
| `mix` | 0 to 1 | 1 | Balance between clean and crushed sound. |

## Ring / shift

`"stage": "ring"`: Multiplies with an oscillator, or shifts every frequency by a fixed amount.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `mode` | `"ring"`, `"shift"` | `"ring"` | Ring adds clangorous sidebands; shift moves all partials together. |
| `hz` | 0.5 to 2000 Hz | 60 Hz | Oscillator frequency or shift distance. |
| `wobble` | 0 to 1 | 0 | How much the frequency drifts. |
| `wobble_rate` | 0.05 to 12 Hz | 0.6 Hz | How fast it drifts. |
| `mix` | 0 to 1 | 0.5 | Balance between original and modulated sound. |

## Tremolo

`"stage": "tremolo"`: Loudness modulation, from gentle pulse to failing connection.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `rate` | 0.1 to 60 Hz | 6 Hz | Speed of the modulation. |
| `depth` | 0 to 1 | 0.5 | How far the level drops. |
| `shape` | `"sine"`, `"square"`, `"random"` | `"sine"` | Smooth, on/off or unpredictable. |

## Glitch

`"stage": "glitch"`: Catches short slices of speech and repeats them.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `rate` | 0.5 to 16 Hz | 4 Hz | How often a repeat may start. |
| `chance` | 0 to 1 | 0.3 | Probability of a repeat each time. |
| `length` | 10 to 200 ms | 60 ms | Typical slice length. |
| `reverse` | 0 to 1 | 0.2 | Probability that a slice plays backwards. |
| `mix` | 0 to 1 | 1 | Level of the repeats. |

## Vocoder

`"stage": "vocoder"`: Eighteen bands of speech imposed on a synthesizer or on noise.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `carrier` | `"saw"`, `"pulse"`, `"noise"` | `"saw"` | The sound that is made to speak. |
| `note` | 40 to 440 Hz | 110 Hz | Pitch of the synthesizer. |
| `spread` | 0 to 1 | 0 | From a detuned unison to an open chord. |
| `noise` | 0 to 1 | 0.12 | Noise in the carrier; helps consonants. |
| `smear` | 5 to 250 ms | 18 ms | Longer values blur syllables together. |
| `clarity` | 0 to 1 | 0.35 | Lets original sibilants through. |
| `mix` | 0 to 1 | 1 | Balance between original and vocoded voice. |

## Breath

`"stage": "breath"`: Air that follows the shape of the voice, up to a full whisper.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `amount` | 0 to 1 | 0.25 | Level of added breath. |
| `tilt` | -1 to 1 | 0.2 | Darker or brighter air. |
| `whisper` | 0 to 1 | 0 | Fades out the voiced sound underneath. |

## Chorus

`"stage": "chorus"`: Modulated copies for width, doubling or vibrato.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `rate` | 0.05 to 10 Hz | 0.7 Hz | Speed of the movement. |
| `depth` | 0 to 12 ms | 2 ms | Amount of pitch movement. |
| `delay` | 0.5 to 30 ms | 12 ms | Distance between voice and copies. |
| `feedback` | 0 to 0.9 | 0 | Turns the effect into a flanger. |
| `voices` | 1 to 4 | 2 | Number of copies. |
| `mix` | 0 to 1 | 0.4 | Balance between voice and copies. |

## Echo

`"stage": "echo"`: Repeats with tone control and tape wow.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `time` | 5 to 1200 ms | 260 ms | Gap between repeats. |
| `feedback` | 0 to 0.92 | 0.35 | How many repeats. |
| `tone` | 500 to 16000 Hz | 4500 Hz | Each repeat loses highs above this. |
| `wow` | 0 to 1 | 0 | Uneven tape speed. |
| `mix` | 0 to 1 | 0.3 | Loudness of the repeats. |

## Reverb

`"stage": "reverb"`: Algorithmic room with early reflections and a diffuse tail.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `size` | 0 to 1 | 0.5 | Distance between the walls. |
| `decay` | 0.1 to 12 s | 1.6 s | Time for the tail to fade by 60 dB. |
| `damp` | 600 to 18000 Hz | 6000 Hz | Lower means softer walls. |
| `predelay` | 0 to 150 ms | 12 ms | Silence before the room answers. |
| `low_cut` | 20 to 1000 Hz | 120 Hz | Keeps rumble out of the tail. |
| `motion` | 0 to 1 | 0.2 | Slow movement inside the tail. |
| `early` | 0 to 1 | 0.4 | Level of the first distinct reflections. |
| `mix` | 0 to 1 | 0.25 | At 0.5 voice and room are equally loud; beyond that the voice recedes. |

## Compressor

`"stage": "compressor"`: Evens out loud and quiet passages.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `threshold` | -60 to 0 dB | -24 dB | Level above which gain is reduced. |
| `ratio` | 1 to 20 :1 | 3 :1 | Strength of the reduction. |
| `attack` | 0.1 to 100 ms | 6 ms | Reaction time. |
| `release` | 10 to 1000 ms | 120 ms | Recovery time. |
| `makeup` | 0 to 24 dB | 4 dB | Gain added afterwards. |
| `mix` | 0 to 1 | 1 | Blend with the uncompressed signal. |

## Gate

`"stage": "gate"`: Quietens the gaps between words.

| Parameter | Range | Default | |
| --- | --- | --- | --- |
| `threshold` | -80 to -10 dB | -48 dB | Sound below this is reduced. |
| `range` | 0 to 80 dB | 30 dB | How far it is reduced. |
| `hold` | 0 to 500 ms | 120 ms | Time to stay open after speech. |
| `release` | 5 to 1000 ms | 120 ms | Closing time. |
