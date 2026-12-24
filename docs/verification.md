# What was tested, and what was not

Results for version 0.1.0, measured on 24 December 2026. "Container" is a cloud Linux machine with four
shared processor cores and PulseAudio null devices, so there is no real sound card in any of these numbers.

## Automated tests

| Area | Command | Checks |
| --- | --- | --- |
| Signal processing | `cargo test -p voxform-dsp` | Pitch and resonance accuracy, transparency, limiter ceiling, no allocation on the audio thread, stability with extreme settings and broken input, presets |
| Devices, streams, soundboard | `cargo test -p voxform-platform -p voxform-audio` | Cable detection, pairing, resampling, decoding |
| Application | `cargo test -p voxform-app` | Settings, migration, shortcuts, presets, packs, backup, soundboard |
| Interface | `npm test` | Every page against a simulated backend, preset schema against the engine |
| Live audio, Linux | `scripts/pulse-test.sh` | See below |
| Website | `npm run build -w apps/website`, then `npm run test:browser -w apps/website` | Layout from 320 to 2200 pixels, keyboard, axe, reduced motion, links, content policy, no audio before a click, the demo really changes the voice, microphone closes at once, no download offered without a release |
| Installer | `scripts/windows-smoke.ps1`, `scripts/linux-smoke.sh` | Install, start, second start, uninstall, data kept |

All of them run on every push, see [ci.yml](../.github/workflows/ci.yml).

## Live audio on Linux

`scripts/pulse-test.sh` starts a private sound server with a virtual microphone and plays into it while a
separate program records from **Voxform Microphone**, just as a call would. Verified:

- the changed voice arrives, bypass and mute work
- 60 quick voice changes without a gap
- sounds for everyone, and sounds only for the monitor
- the route test passes, and detects a muted cable
- unplugged microphone returns after 1.6 s, lost route after 1.0 s
- feedback loops are refused, all devices are closed when the voice changer is off

**Delay from microphone to the recording program**, measured with clicks and the Transparent voice:

| Buffering | Measured | Shown in the app |
| --- | --- | --- |
| Low | 19 ms | 4 to 5 ms more |
| Balanced | 33 ms | 4 to 5 ms more |
| Safe | 60 ms | 4 to 5 ms more |

Voices that shift pitch add up to 17 ms, plus 1.5 ms for the limiter. Real devices add their own delay.

Ten minutes with Cosmic and Grand Hall, while the machine was also compiling: one interruption, load 11 %.

## Processor and memory

| | Container |
| --- | --- |
| One voice, share of one core (`voxform bench`) | 0 to 2.7 % |
| One soundspace | 0.1 to 0.9 % |
| Timeline | about 2 % |
| Whole application, live, window open | about 25 % of one core, 290 MB, including the web view with software rendering |

## Voices

Pitch, measured on speech of three speakers: Deep moves −2.6 to −3.0 semitones (set to −3.2), Tiny +7.6 to +8.4
(set to +8.5).

Clarity, as the word error rate of a speech recogniser (Whisper base.en) for a low, a middle and a high
speaker. The clips are short, so one word is about 4 %.

| Voice | Low | Middle | High |
| --- | --- | --- | --- |
| Transparent | 0 | 0 | 0 |
| Clean, Deep, Tiny, Android, Gravel | 0 to 4 | 4 to 18 | 0 |
| Giant, Ancient | 4 | 4 to 7 | 4 to 9 |
| Hologram, Circuit | 4 | 18 | 4 to 22 |
| Vocoder | 29 | 36 | 22 |
| Cosmic, Spectral | 36 to 46 | 57 to 68 | 22 to 35 |
| Glitch, Broken Signal | 39 to 57 | 57 to 64 | 43 to 57 |
| Timeline, every decade | up to 21 | up to 21 | up to 21 |

## The application on a virtual screen

Walked through by hand on Linux under X11: setup with creating and testing the route, all pages, global
shortcuts with another window in front, overlay (move, expand, click-through, position after a restart),
importing and playing sounds, closing to the tray while audio continues.

## Not verified

Nobody has done any of this yet:

- **Listening tests by people**, other than through the measurements above
- **Sound on a real Windows computer**: real microphones, VB-CABLE or Voicemeeter, Bluetooth, sleep and wake
- **Discord, OBS, games and browsers** receiving the voice on Windows
- Overlay above real games, several screens with different scaling
- Screen readers
- Sessions longer than ten minutes
- macOS

Use the [manual checklist](manual-test-checklist.md) for these.
