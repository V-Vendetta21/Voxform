# Security

## Reporting a problem

Please report vulnerabilities [privately on GitHub](https://github.com/V-Vendetta21/Voxform/security/advisories/new),
not in a public issue. Say what an attacker could do, how to reproduce it, and which version you used.
This is a volunteer project without a guaranteed response time. Fixes go into the newest version only.

## What Voxform promises

- **Microphone audio stays in memory.** It is processed in small buffers that are overwritten all the
  time. Nothing writes it to disk or sends it anywhere. The route test plays a tone and measures only
  that tone.
- **The microphone is only open while the voice changer is on.** You turn it on. If it was on when Voxform
  was closed, it resumes at the next start; a switch in settings turns that off. A restored backup never
  opens the microphone.
- **Two network destinations, both on request.** The app contacts `raw.githubusercontent.com` when you look
  for new voices, and by itself only if you turn on automatic checks. It contacts `download.vb-audio.com` once
  if you press **Set up VB-CABLE**. It sends no identifier. There is no telemetry.
- **Presets are data.** Voices, soundspaces and packs are JSON with a fixed list of stages and value
  ranges. They cannot contain or load code. Files are limited in size and checked before use. Official
  packs must also match the size and SHA-256 checksum in the index.
- **No driver of its own, and none behind your back.** On Windows, **Set up VB-CABLE** downloads the official
  package from its maker, compares it with the SHA-256 checksum built into Voxform, and opens the maker's
  setup. Any other file is refused. Windows asks for your permission, and you confirm the installation in
  that setup.
- **System settings are borrowed, not taken.** Only if you switch on **Use Voxform in all applications** does
  it change the default microphone, and only while the voice changer is on. The old one is written down
  first and comes back afterwards, also after a crash or an uninstall.
- **No injection.** Voxform does not touch other processes and does not hook games. The overlay is an
  ordinary window.
- **Shortcuts, not keylogging.** Only the combinations you see in settings are registered with the
  system. No other key press reaches Voxform.

The [website](https://getvoxform.vercel.app) sets no cookies and has no analytics. Its demo processes sound in
the browser. Vercel hosts the page, and the page asks GitHub for the newest release, so both see a visit
the way every web server does.

A way to break one of these promises is a security problem, even without a classic exploit.

## Known limits

- Builds are **not code-signed** yet. Windows SmartScreen will warn about them. Compare the SHA-256
  checksum from the release page, or build from source.
- The pack index is protected by HTTPS and by the access rights of this repository. There is no separate
  signature.
- Windows has no documented way for a program to change the default microphone. Voxform uses the same internal
  interface as the Windows sound settings and checks the result. If an update of Windows removes it, the switch
  reports that, and choosing the microphone by hand still works.
- Audio files you add to the soundboard are decoded by Symphonia, a memory-safe decoder.
