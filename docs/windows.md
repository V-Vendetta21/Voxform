# Windows: the virtual microphone, drivers and signing

## Why a virtual cable is needed

An application can only choose a microphone that Windows lists. Such an entry comes from a driver. There
is no supported way for an ordinary program to add one.

Voxform therefore plays the changed voice into a **virtual cable**: a driver made by someone else that
shows up as a speaker on one side and as a microphone on the other. The setup assistant finds common
cables, picks the matching ends, and tests them with a short tone.

| Cable | Choose in Voxform | Choose in the other application |
| --- | --- | --- |
| [VB-CABLE](https://vb-audio.com/Cable/) | CABLE Input | CABLE Output |
| [Voicemeeter](https://vb-audio.com/Voicemeeter/) | Voicemeeter Input | Voicemeeter Out B1 |

These are products of VB-Audio Software with their own licence, and Voxform does not contain them.

## Setting up VB-CABLE from the app

If no cable is found, the assistant and the audio settings offer **Set up VB-CABLE**. It

1. downloads the official package from `download.vb-audio.com`,
2. compares it with the checksum in [`cable.rs`](../apps/desktop/core/src/cable.rs) and refuses any other file,
3. opens VB-Audio's own setup. Windows asks for permission; you press **Install Driver** there,
4. puts the default speakers and microphone back if Windows moved them to the cable, and selects the cable.

VB-Audio recommends a restart afterwards. If the cable does not show up before that, Voxform says so and
continues after the restart. The driver carries a signature by Microsoft (Windows Hardware Compatibility
Publisher), so it needs no change to Secure Boot or other protections.

VB-CABLE is a donationware, all participations are welcome: [www.vb-cable.com](https://www.vb-cable.com). The
package is not bundled on purpose: VB-Audio's website allows that for free programs, but the licence text inside
the package asks for the author's agreement first.

**For maintainers:** when VB-Audio publishes a new package, the checksum no longer matches and the button
explains that. Look at the new package, test it with `scripts/windows-sound.ps1`, then update `URL`, `SIZE` and
`SHA256`.

To remove VB-CABLE, use Windows settings, Apps, "VBCABLE, The Virtual Audio Cable". Uninstalling Voxform leaves
it alone.

## Use Voxform in all applications

Most programs record from the default microphone unless told otherwise. With this switch, the far end of the
cable is the default microphone **while the voice changer is on**, for ordinary programs and for calls. Voxform
itself keeps listening to your real one, by name.

- Programs set to "Default" follow. Some do so at once, some only after a restart of the program. A program in
  which you picked a certain microphone keeps it.
- Your microphone comes back when you turn off the voice changer or the switch, quit Voxform or uninstall it.
  If Voxform had no chance to do that, for example after a crash, the default stays on the cable, which is
  silent. The next login or the next start of Voxform repairs it.
- If you choose another default microphone in Windows, Voxform leaves it and tells you. If Windows itself
  switches to a headset you just plugged in, Voxform switches back, so that nobody suddenly hears your real
  voice.
- If the cable or your microphone fails while Voxform is on, others hear silence, not your real voice.

There is no way to do this for programs that are set to one fixed microphone. Voxform would have to reach into
them, and it does not do that.

## Why Voxform has no driver of its own

A kernel driver that people can install without weakening their computer needs:

1. an extended validation (EV) code-signing certificate issued to a legal entity,
2. a Microsoft Hardware Dev Center account for that entity,
3. attestation or WHQL signing by Microsoft for every build,
4. somebody who answers for crashes in the kernel, because that is what driver faults cause.

The project has none of these today. Test-signed drivers would require people to turn off Secure Boot or
driver checks. Voxform will not ask for that. Work on a driver can start in the open once 1 to 3 exist;
Microsoft's [SysVAD sample](https://github.com/microsoft/Windows-driver-samples/tree/main/audio/sysvad)
is the usual starting point.

On **Linux** no driver is needed. Voxform creates a virtual microphone in PulseAudio or PipeWire, removes
it when you ask, and changes the default microphone only if you switch that on.

For **macOS** there is code that recognises BlackHole, but nobody has built or tested it. It is not a
supported platform yet.

## Unsigned installer

The installer is not signed, so SmartScreen shows "Windows protected your PC". That warning is correct:
Windows cannot tell who built the file. Compare the checksum with `SHA256SUMS` on the release page, or,
for a test build, with the one on the [website](https://getvoxform.vercel.app/#download). Or
[build it yourself](../README.md#build-from-source).

To sign builds, a maintainer needs an OV or EV certificate, or access to a service such as Azure Trusted
Signing, and adds the signing command to `bundle.windows` in `apps/desktop/src-tauri/tauri.conf.json`.
Credentials belong into the repository secrets, never into the repository.

## What the installer does

- Installs for the current user, without administrator rights, into `%LOCALAPPDATA%\Voxform`.
- Fetches Microsoft's WebView2 runtime from Microsoft if the computer does not have it. Windows 11 does.
- Installs no driver and no service. The cable is a separate step inside the app. It adds itself to startup only if you switch that on in the app.

Uninstalling removes the program. Your settings, presets and sounds stay in
`%APPDATA%\io.github.v-vendetta21.voxform` unless you tick the box that deletes them. Virtual cables are
never touched.
