# What was tested, and what was not

Results for version 0.1.0, measured on 24 December 2026. "Container" is a cloud Linux machine with four
shared processor cores and PulseAudio null devices, so there is no real sound card in any of these numbers.

## Automated tests

| Area | Command | Checks |
| --- | --- | --- |
| Signal processing | `cargo test -p voxform-dsp` | Pitch and resonance accuracy, transparency, limiter ceiling, no allocation on the audio thread, stability with extreme settings and broken input, presets |
| Devices, streams, soundboard | `cargo test -p voxform-platform -p voxform-audio` | Cable detection, pairing, resampling, decoding |
| Application | `cargo test -p voxform-app` | Settings, migration, shortcuts, presets, packs, backup, soundboard, default microphone, unpacking VB-CABLE |
| Interface | `npm test` | Every page against a simulated backend, preset schema against the engine |
| Live audio, Linux | `scripts/pulse-test.sh` | See below |
| Live audio, Windows | `scripts/windows-sound.ps1` | See below |
| Website | `npm run build -w apps/website`, then `npm run test:browser -w apps/website` | Layout from 320 to 2200 pixels, keyboard, axe, reduced motion, links, content policy, no audio before a click, the demo really changes the voice, microphone closes at once, only a test build offered without a release, checksum of that build |
| Installer | `scripts/windows-smoke.ps1`, `scripts/linux-smoke.sh` | Install, start, second start, uninstall, data kept |

All of them run on every push, see [ci.yml](../.github/workflows/ci.yml).

## Live audio on Linux

`scripts/pulse-test.sh` starts a private sound server with a virtual microphone and plays into it while a
separate program records from **Voxform Microphone**, just as a call would. Verified:

- the changed voice arrives, bypass and mute work
- 60 quick voice changes without a gap
- sounds for everyone, and sounds only for the monitor
- the route test passes, and detects a muted cable
- a second program can start listening without disturbing the first
- an unplugged microphone is not replaced by another one, and unplugged headphones do not move the voice to
  the loudspeakers, not even for a moment
- both the microphone and a lost route are live again within half a second after they are back
- with **Use Voxform in all applications**, a program that was already recording from the default microphone
  hears the changed voice without being touched, and silence when Voxform is muted; the old microphone comes back
- feedback loops are refused, all devices are closed when the voice changer is off

**Delay from microphone to the recording program**, measured with clicks and the Transparent voice:

| Buffering | Measured | Shown in the app |
| --- | --- | --- |
| Low | 19 ms | 19 ms |
| Balanced | 32 ms | 31 to 33 ms |
| Safe | 60 ms | 60 ms |

Voices that shift pitch add up to 17 ms, plus 1.5 ms for the limiter. Real devices add their own delay.

Ten minutes with Cosmic and Grand Hall, while two other programs kept a core busy each: two interruptions of
together 27 ms, load 11 %.

With twelve busy programs on the four cores, ten recordings of 12 seconds: six without a gap, four with one or
two gaps, the longest 8 ms. Voxform does not ask for real-time priority on Linux, so a machine without any
free core can interrupt it.

## Windows

On a Windows Server 2025 build machine, on every push:

- the engine tests pass
- the installer (4.8 MB, not signed) installs into the profile of the current user
- the window opens and fits the screen, a second start hands over to the first
- uninstalling removes the program and keeps settings and presets

This says nothing about sound on Windows, see [below](#not-verified).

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

## Live audio on Windows

`scripts/windows-sound.ps1` and `scripts/windows-smoke.ps1` run on a virtual machine with Windows Server 2025 for
every push. It has no sound card, so Voicemeeter stands in for the microphone and headphones of a person.
Verified:

- the official VB-CABLE package is downloaded, matches its checksum, installs, and is found without a restart
- when Windows keeps programs away from the microphone, the app says that instead of just failing
- the route test passes, a tone arrives at the other end of the cable at its original level, and 200 changes of
  voice in 20 seconds caused 1 interruption
- with **Use Voxform in all applications**, the cable is the default microphone within a quarter of a second,
  and another program that uses the default one listens to it
- the old default microphone comes back after switching off, closing, a crash with a later start, and
  uninstalling

This does not show that it works on every computer. The machine accepts test-signed drivers, which an ordinary
Windows does not; VB-CABLE carries a regular signature by Microsoft, so that should make no difference. The
test installs the driver with VB-Audio's silent switch, while people press **Install Driver**. The app estimated
a delay of about 80 ms there. That is an estimate on a virtual machine, not a measurement.

## The application on a virtual screen

Walked through by hand on Linux under X11: setup with creating and testing the route, all pages, global
shortcuts with another window in front, overlay (move, expand, click-through, position after a restart),
importing and playing sounds, closing to the tray while audio continues.

## Not verified

Nobody has done any of this yet:

- **Listening tests by people**, other than through the measurements above
- **Sound on a real Windows computer**: real microphones and sound cards, Bluetooth, sleep and wake
- **Discord, OBS, games and browsers** receiving the voice on Windows
- Overlay above real games, several screens with different scaling
- Screen readers
- Sessions longer than ten minutes
- macOS

Use the [manual checklist](manual-test-checklist.md) for these.
