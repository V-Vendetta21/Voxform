<h1><img src="packages/ui/brand/icon.svg" width="40" alt="" align="top"> Voxform</h1>

A free, open-source voice changer that works live, on your own computer. Pick a voice, a place or a point on
the Timeline, and your game, call or stream hears it. No account, no cloud, no recordings.

**[Try the engine in your browser](https://getvoxform.vercel.app)**

![Voices in the Voxform Control Center](docs/images/voices.png)

> **Status: in development.** The engine and the application work and are tested, but there is no release yet,
> and nobody has gone through the [manual checklist](docs/manual-test-checklist.md) on a real Windows computer.
> For that there is a [test build for Windows](https://getvoxform.vercel.app/#download), not signed. You can also
> [build it from source](#build-from-source).

## What it does

- **28 voices**, from a tidier you to a broken radio signal. All made for Voxform, none imitates a real
  person.
- **Timeline.** One continuous morph along an age-inspired scale from 10 to 100. An effect, not an age
  estimate.
- **Voice Lab.** Build your own voice from 16 stages, with undo, comparison and the measured cost.
- **13 soundspaces** that put you in a hall, behind a door or at the edge of a black hole, plus noise
  suppression, gate, levelling and equaliser for the microphone.
- **Soundboard** for your own files, with trimming, shortcuts and a choice of who hears them.
- **Overlay, tray and global shortcuts**, so that you never have to leave your game.
- **Weekly packs.** New voices as plain data, checked against a checksum. No updates of the app needed.
- **One switch for all applications.** While Voxform is on, it is the default microphone of the computer. Your
  own comes back when you turn it off.
- **A route test** that listens on the other side of the cable, instead of a green light that means nothing.

| | |
| --- | --- |
| ![Timeline](docs/images/timeline.png) | ![Voice Lab](docs/images/lab.png) |
| ![Soundspace](docs/images/soundspace.png) | ![Audio settings](docs/images/settings.png) |

## Platforms

| | State | Virtual microphone |
| --- | --- | --- |
| **Windows 10, 11** | Main target. Builds, installs, starts and passes the engine tests on a build server. Sound through real hardware is not verified yet. | Needs a virtual cable. The app gets [VB-CABLE](https://vb-audio.com/Cable/) from its maker for you, if you ask it to. [Why](docs/windows.md) |
| **Linux** (PulseAudio, PipeWire) | Experimental. Live audio is tested automatically from microphone to another application. | Created by Voxform, no driver needed |
| **macOS** | Untested | |

## Limits you should know

- On Windows, other applications can only hear Voxform through **a virtual cable, a driver by another maker**.
  Voxform contains no driver and does not pretend to. It can fetch VB-CABLE and open its setup for you. VB-CABLE
  is a donationware, all participations are welcome: [www.vb-cable.com](https://www.vb-cable.com).
- An application in which you picked a certain microphone keeps it. Set it to "Default" once, or choose the
  cable there.
- Installers are **not signed**. Windows will warn you.
- Live processing adds a delay. Measured from microphone to route on a virtual sound card under Linux: 32 ms with
  the default setting, 19 ms with the lowest. Your hardware will differ; the app shows its own estimate.
- Extreme voices cost clarity. Glitch, Broken Signal and Spectral are hard to understand on purpose.
- The overlay cannot appear above games in exclusive fullscreen.
- Some anti-cheat systems or competitions have rules about voice software. Voxform touches no game, but the
  rules are theirs.

[docs/verification.md](docs/verification.md) lists what was measured, how, and what was not.

## Build from source

You need [Rust](https://rustup.rs) 1.89 or newer and [Node.js](https://nodejs.org) 22 or newer.

**Windows** additionally needs the "Desktop development with C++" workload of the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

**Debian, Ubuntu:**

```bash
sudo apt install build-essential libasound2-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev patchelf pulseaudio-utils
```

Then, everywhere:

```bash
git clone https://github.com/V-Vendetta21/Voxform.git && cd Voxform && npm install
```

Run it:

```bash
npm run app
```

Build an installer into `target/release/bundle`:

```bash
npm run bundle -w apps/desktop
```

### Without a window

The same engine works on the command line:

```bash
cargo run --release -p voxform-cli -- render speech.wav result.wav --voice core.abyss --space space.cave
```

`voxform --help` lists everything else, including live audio, benchmarks and preset tools.

## First steps

1. The assistant asks for your microphone and shows its level.
2. Set up or choose the cable, then press **Test the route**.
3. Turn on **Use Voxform in all applications**. Discord, OBS, browsers and games follow as long as their
   microphone is set to "Default". Or leave it off and choose the other end of the cable where you want it.
4. Turn off that application's own noise suppression if a voice sounds chopped.

Default shortcuts are `Ctrl+Shift+F1` to `F5` for pinned voices, `F7` and `F8` for previous and next, `F9` for
bypass, `F10` for mute, `F11` and `F12` for the overlay. All can be changed.

## Take part

- [Write a voice](docs/presets.md). It is a small JSON file.
- [Contribute code or presets](CONTRIBUTING.md), and read how it is [built](docs/architecture.md).
- [Publish a weekly pack](docs/weekly-packs.md), for maintainers.
- [Roadmap](docs/roadmap.md), [changelog](CHANGELOG.md), [security and privacy](SECURITY.md).

## Use it well

Voices are effects. Do not use them to deceive or harass anyone, and tell people when it matters that they
are not hearing your natural voice.

## Licence

[MIT](LICENSE) for the code: short, well known, and it lets anyone build on Voxform, including in closed
products. Presets are [CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/), so that voices can be mixed
and shared without paperwork. [Third-party notices](THIRD_PARTY_NOTICES.md).
