# Manual test checklist

Automated tests cover signal processing, settings, the interface, live audio through virtual devices on Linux
and Windows, and installing and starting on Windows. They cannot judge how something sounds, or replace a real
sound card, driver, game or call. Go through this list on a real computer before calling a version ready.

Note the Windows version, sound hardware, cable product and version, and the result of each line.

## Installation (Windows 10 and 11)

- [ ] A standard user account can install without an administrator prompt.
- [ ] SmartScreen shows the unsigned warning; the checksum matches the release page, or the website for a test build.
- [ ] Voxform starts from the start menu, and a second start brings the first window to the front.
- [ ] Uninstall without the data option, install again: settings, presets and sounds are still there.
- [ ] Uninstall leaves the virtual cable alone and brings the old default microphone back.
- [ ] A new version installed over an old one keeps everything.

## Setup and route

- [ ] Without a cable, the assistant says so. **Set up VB-CABLE** leads to a Windows prompt that names VB-Audio's
      author as publisher, then to their setup. Saying no at the prompt changes nothing.
- [ ] After the setup the cable is selected, if necessary after a restart. Music still plays where it did before.
- [ ] **Use Voxform in all applications**: Discord, a browser call and a game, all set to "Default", hear the
      changed voice. Note which of them had to be restarted. After turning Voxform off they hear the plain voice.
- [ ] With it on: plug in a headset with a microphone, log out and in, end Voxform in the task manager and log in
      again. The old default microphone is back each time Voxform is off.
- [ ] **Test the route** passes. With the cable muted or its other end disabled, it fails with a useful text.
- [ ] Discord voice test, OBS audio meter, and a browser call all receive the changed voice from the cable.
- [ ] A game with voice chat receives it.
- [ ] With **Hear yourself** off, nothing is audible locally. With it on, only through the chosen headphones.

## Sound

Use headphones and at least one low and one high speaker.

- [ ] **Transparent** and **Bypass** sound like the microphone.
- [ ] Every voice is understandable except those meant to be broken (Glitch, Broken Signal, Spectral).
- [ ] Switching voices quickly while speaking gives no clicks, gaps or jumps in loudness.
- [ ] Dragging the Timeline from 10 to 100 while speaking is smooth.
- [ ] Noise suppression removes a fan or keyboard and leaves speech natural.
- [ ] Soundboard: play for everyone, through the voice, and only for yourself. **Stop all** stops at once.
- [ ] Clap test with a second recorder: delay is close to the value in the status line.

## Devices

- [ ] USB microphone: unplug while live, with a second microphone present. The second one is never heard.
      Plug in again. Audio returns by itself.
- [ ] Headphones: unplug while monitoring. The voice does not come out of the loudspeakers.
- [ ] Bluetooth headset connects and disconnects while live.
- [ ] Change the sample rate of a device in Windows sound settings while live.
- [ ] Sleep and wake the computer while live.
- [ ] Another application opens the microphone in exclusive mode: a clear message, no crash.
- [ ] Windows microphone permission switched off: the message says where to turn it on.

## Overlay, tray and shortcuts

- [ ] Overlay stays above a borderless or windowed game. (Exclusive fullscreen hides it. That is expected.)
- [ ] Click-through on: clicks reach the game. The shortcut turns it off again.
- [ ] Position survives a restart, also with two screens and different scaling. It never opens off screen.
- [ ] Shortcuts work while a game is in front. One that another program owns is reported as unavailable.
- [ ] Closing the window keeps audio running, the tray menu works, **Quit** ends the process.

## Endurance

- [ ] Two hours live in a call: no growing delay, no rising memory, interruptions count close to zero.
- [ ] Processor use while a demanding game runs; no audible interruptions with the **Balanced** setting.

## Accessibility

- [ ] Everything can be reached and used with the keyboard. Focus is always visible.
- [ ] Narrator reads names and values of voices, sliders and switches.
- [ ] Reduced motion in Windows stops moving traces. High contrast works. 200 % scaling works.
