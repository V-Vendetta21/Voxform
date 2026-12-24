# Architecture

```text
 microphone ─► capture ─► rate matching ─► clean-up ─► voice ─► soundspace ─► mix ─► limiter ─► route ─► other apps
                                                                              ▲          └────► monitor (optional)
                                                                        soundboard
```

Everything in this line runs on your computer, in memory, in blocks of a few milliseconds.

## Parts

| Path | What it is | Knows about |
| --- | --- | --- |
| `engine/dsp` | All signal processing, the preset format, the bundled library. No operating system calls. | nothing else |
| `engine/platform` | Which devices are virtual cables, how they pair up, the Linux virtual microphone, the default devices of the system. | operating system |
| `engine/audio` | Live streams, clock drift, recovery, soundboard decoding and mixing, route test. | dsp, platform |
| `engine/cli` | `voxform` for the command line: render, lint, calibrate, bench, live audio. | the three above |
| `engine/wasm` | The same DSP code compiled for the website demo. | dsp |
| `apps/desktop/core` | Settings, library, shortcuts, packs, soundboard. Plain Rust, testable without a window. | engine |
| `apps/desktop/src-tauri` | Windows, tray, overlay, global shortcuts, commands. | core |
| `apps/desktop/src` | The interface, React and TypeScript. | commands only |
| `apps/website` | The public site. | wasm, ui |
| `packages/ui` | Colours, type, icons and voice traces shared by app and site. | |
| `packages/preset-schema` | JSON Schema, stage tables and a validator without dependencies. Generated from the engine. | |
| `presets`, `releases` | Bundled presets, and weekly packs with their index. | |

## Threads

- **Audio thread.** Owned by the sound system. It never allocates, locks, waits, logs or touches files. A
  test replaces the allocator and fails if any preset or switch allocates.
- **Control thread.** Opens and closes devices, builds processing chains, decodes sounds. Finished chains
  travel to the audio thread through a lock-free queue, old ones travel back to be freed.
- **Interface.** Sends commands and reads meters from atomics. If it freezes, audio continues.

## Voice engine

The voice stage finds the glottal cycles of voiced speech with a YIN-style detector, cuts one grain per
cycle and lays the grains out again at the wanted distance (pitch-synchronous overlap-add after Lent).
Distance sets the pitch. Stretching each grain sets the resonances. Because both are independent, a deep
voice does not sound like slowed tape. Unvoiced sounds keep their timing, which keeps consonants clear.

Jitter, shimmer, creak and tremor change individual cycles. That is how the Timeline ages a voice without
a recording of anyone and without a neural network.

Look-ahead depends on the lowest pitch to be tracked and on the size of the shift. The engine reports the
delay of the actual chain; the app shows measured and reported values, never a fixed promise.

## Switching without gaps

A new chain is built beside the old one and the output crossfades for a few milliseconds. Tails of echoes
and reverbs fade out rather than being cut. Parameters are smoothed per sample or per block.

## When something goes wrong

- A stage that produces non-finite or runaway values is caught. The output fades to your dry voice and the
  interface says so.
- A device that disappears is reopened as soon as it returns. Voxform does not silently move your voice to
  another device. PulseAudio and PipeWire would do that by themselves, so on Linux
  [`pulse.rs`](../engine/audio/src/pulse.rs) opens streams that are not allowed to move.
- Microphone and output run on different clocks. A resampler follows the drift, so buffers do not run
  empty or full over hours.
- The limiter keeps every output below −1 dBFS, whatever the chain does.
- "Use Voxform in all applications" changes a setting of the system, so the old default microphone is written to
  a file before anything else happens. [`everywhere.rs`](../apps/desktop/core/src/everywhere.rs) puts it back when
  the voice changer stops, at the next start after a crash, at the next login, and when the uninstaller calls
  the program with `--release-microphone`.
- The input of a virtual cable cannot be chosen as microphone for the same cable, which would be a loop.

## Data on disk

`settings.json`, `presets/`, `packs/` and `sounds/` in the application data folder. `default-microphone.json` and
`before-cable.json` exist only while there is something to put back. Files are written to a
temporary name first and then renamed. A damaged settings file is set aside and defaults are used. Audio
from the microphone is never among them.
