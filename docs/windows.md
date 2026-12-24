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

These are products of VB-Audio Software with their own licence. Voxform does not contain them, does not
download them and does not run their setup. Get them only from the maker's site.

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
it when you ask, and leaves other sound settings alone.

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
- Installs no driver and no service. It adds itself to startup only if you switch that on in the app.

Uninstalling removes the program. Your settings, presets and sounds stay in
`%APPDATA%\io.github.v-vendetta21.voxform` unless you tick the box that deletes them. Virtual cables are
never touched.
