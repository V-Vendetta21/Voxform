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
- **One network destination.** The app contacts `raw.githubusercontent.com` when you look for new voices,
  and only then unless you turn on automatic checks. It sends no identifier. There is no telemetry.
- **Presets are data.** Voices, soundspaces and packs are JSON with a fixed list of stages and value
  ranges. They cannot contain or load code. Files are limited in size and checked before use. Official
  packs must also match the size and SHA-256 checksum in the index.
- **No driver, no injection.** Voxform installs no driver, does not touch other processes and does not
  hook games. The overlay is an ordinary window.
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
- Audio files you add to the soundboard are decoded by Symphonia, a memory-safe decoder.
