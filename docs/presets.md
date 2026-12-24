# Write your own voice

A Voxform voice is a small JSON file: a list of effect stages and their settings. It holds no audio, no
code and no model. The same format describes soundspaces.

## The quick way

1. Open a voice in the app and choose **Open a copy in Voice Lab**, or start from an empty chain.
2. Change it while you listen. Undo and compare are in the toolbar, together with the measured cost in
   processor time and delay.
3. Save it. It appears under **Voices, Yours**, where you can export it to a file and share it.

The code view in Voice Lab shows the file itself and accepts edits.

## The file

```json
{
  "$schema": "../packages/preset-schema/preset.schema.json",
  "schema": 1,
  "kind": "voice",
  "id": "yourname.your-voice",
  "version": "1.0.0",
  "name": "Your Voice",
  "description": "One sentence that says how it sounds, not who it sounds like.",
  "category": "character",
  "tags": ["low", "warm"],
  "engine": 1,
  "author": "Your name or alias",
  "license": "CC0-1.0",
  "gain_db": 0,
  "chain": [
    { "stage": "voice", "params": { "pitch": -2, "formant": -1 } },
    { "stage": "compressor", "params": { "threshold": -24, "ratio": 3 } }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `schema` | Version of this file format. Always `1` for now. |
| `kind` | `voice` or `soundspace`. The third kind, `timeline`, morphs between anchors and is described below. |
| `id` | `namespace.name` in lowercase letters, digits and hyphens. `core`, `space`, `timeline` and `weekly` belong to this project, `user` to presets made in the app. |
| `version` | Raise it with every change. An update replaces a preset only if its version is higher. |
| `category` | Voices: `natural`, `character`, `synthetic`, `cinematic`, `utility`. Soundspaces: `rooms`, `devices`, `fiction`. `custom` works for both. |
| `engine` | The engine level the preset needs. Older apps show a preset they cannot play as incompatible instead of playing it wrongly. |
| `license` | An [SPDX](https://spdx.org/licenses/) name. Contributions to this repository use `CC0-1.0`. |
| `gain_db` | Balances the preset against the others. `voxform calibrate` works it out. |
| `chain` | Up to 12 stages, from the microphone to the route. A stage can carry `"enabled": false`. |

With `$schema` in place, editors such as VS Code complete names and show ranges while you type.
[stages.md](stages.md) lists all stages and parameters.

### Timeline presets

A `timeline` preset has the same chain plus `anchors`: positions from 10 to 100 with the parameters that
differ there. The engine moves between them on smooth curves. See
[`presets/timeline/decades.json`](../presets/timeline/decades.json).

## Check it

With Node, no installation needed:

```bash
node packages/preset-schema/lint.mjs my-voice.json
```

With the engine, which also measures the delay:

```bash
cargo run --release -p voxform-cli -- lint my-voice.json
```

Listen to it without a microphone:

```bash
cargo run --release -p voxform-cli -- render speech.wav result.wav --voice my-voice.json
```

Match its loudness to your input. This rewrites `gain_db` in the file:

```bash
cargo run --release -p voxform-cli -- calibrate speech.wav my-voice.json
```

## Tips that save time

- `pitch` and `formant` are independent. Moving both together sounds like a different body; moving only
  pitch sounds like the same person speaking higher or lower.
- For large shifts, reduce `intonation` when going down and keep it near 1 when going up.
- Put `compressor` last, before long reverbs. It hides level jumps from the effects in front of it.
- `drive`, `crush` and `ring` cost intelligibility quickly. Use their `mix`.
- Test with more than one speaker. A preset tuned to a low voice can fall apart on a high one.
- Loud is not better. Presets are loudness-matched so that switching voices never startles anyone.

## Contribute it

Contributed voices must be your own work, released as CC0-1.0, and **fictional or descriptive**. Presets
that are named after, tuned to, or advertised as a real person, a performer or somebody else's character
are not accepted. [CONTRIBUTING.md](../CONTRIBUTING.md) explains the steps.
