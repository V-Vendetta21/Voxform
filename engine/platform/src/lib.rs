//! What Voxform knows about virtual audio routes on each platform.
//!
//! Voxform has no driver of its own. On Windows and macOS it recognises virtual cables that the user
//! installed and tells them which endpoint to pick in other applications. On Linux the sound server
//! can create a virtual microphone without a driver, so [`managed`] does that. [`defaults`] can make
//! either of them the system's default microphone while Voxform is on.

use serde::Serialize;

pub mod defaults;

/// A playback endpoint whose audio comes back out of a recording endpoint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VirtualRoute {
    pub product: &'static str,
    /// Name fragments of the matching recording endpoint, most specific first.
    #[serde(skip)]
    capture: Vec<String>,
    /// Created by Voxform rather than by third-party software.
    pub managed: bool,
}

fn norm(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Recognises the playback side of a virtual cable from its endpoint name.
pub fn classify(output_name: &str) -> Option<VirtualRoute> {
    let n = norm(output_name);
    let hit = |product, capture: &[&str], managed| {
        Some(VirtualRoute { product, capture: capture.iter().map(|s| s.to_string()).collect(), managed })
    };
    if n.contains(MANAGED_SINK_LABEL_NORM) {
        return hit("Voxform Microphone", &["voxform microphone"], true);
    }
    for letter in ["a", "b", "c", "d"] {
        if n.contains(&format!("cable-{letter} input")) {
            return Some(VirtualRoute { product: "VB-CABLE", capture: vec![format!("cable-{letter} output")], managed: false });
        }
    }
    if n.contains("hi-fi cable input") {
        return hit("VB-Audio Hi-Fi Cable", &["hi-fi cable output"], false);
    }
    // VB-CABLE also exposes a multichannel twin called "CABLE In 16 Ch". Windows names the playback
    // side of a freshly installed one "Speakers (VB-Audio Virtual Cable)".
    if n.contains("cable input") || n.contains("cable in 16") || n.ends_with("(vb-audio virtual cable)") {
        return hit("VB-CABLE", &["cable output"], false);
    }
    if n.contains("voicemeeter aux input") || n.contains("voicemeeter in 2") {
        return hit("Voicemeeter", &["voicemeeter aux output", "voicemeeter out b2"], false);
    }
    if n.contains("voicemeeter vaio3 input") || n.contains("voicemeeter in 3") {
        return hit("Voicemeeter", &["voicemeeter vaio3 output", "voicemeeter out b3"], false);
    }
    if n.contains("voicemeeter input") || n.contains("voicemeeter in 1") {
        return hit("Voicemeeter", &["voicemeeter output", "voicemeeter out b1"], false);
    }
    if n.contains("virtual audio cable") {
        // "Line 1 (Virtual Audio Cable)" uses one name for both directions.
        return Some(VirtualRoute { product: "Virtual Audio Cable", capture: vec![n], managed: false });
    }
    if n.contains("blackhole") {
        return Some(VirtualRoute { product: "BlackHole", capture: vec![n], managed: false });
    }
    None
}

impl VirtualRoute {
    /// Finds the recording endpoint other applications should use.
    pub fn capture_among<'a>(&self, inputs: impl IntoIterator<Item = &'a str> + Clone) -> Option<&'a str> {
        self.capture.iter().find_map(|frag| inputs.clone().into_iter().find(|i| norm(i).contains(frag.as_str())))
    }

    fn is_capture(&self, input: &str) -> bool {
        let n = norm(input);
        self.capture.iter().any(|c| n.contains(c.as_str()))
    }
}

/// True when `input` is the far end of some virtual cable rather than a real microphone.
pub fn is_virtual_capture(input: &str) -> bool {
    let n = norm(input);
    [
        "voxform microphone",
        "cable output",
        "cable-a output",
        "cable-b output",
        "cable-c output",
        "cable-d output",
        "voicemeeter out",
        "voicemeeter aux output",
        "voicemeeter vaio3 output",
        "virtual audio cable",
        "blackhole",
    ]
    .iter()
    .any(|k| n.contains(k))
        || n.starts_with("monitor of ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    /// The microphone is the other end of the chosen route: Voxform would process its own output.
    MicIsRoute,
    /// Monitoring into the route would send everything twice.
    MonitorIsRoute,
}

/// Rejects combinations that would feed audio back into itself.
pub fn conflict(input: Option<&str>, route: Option<&str>, monitor: Option<&str>) -> Option<Conflict> {
    let route = route?;
    if let Some(i) = input {
        let loops = match classify(route) {
            Some(v) => v.is_capture(i),
            None => norm(i) == norm(&format!("monitor of {route}")),
        };
        if loops {
            return Some(Conflict::MicIsRoute);
        }
    }
    if monitor.is_some_and(|m| norm(m) == norm(route)) {
        return Some(Conflict::MonitorIsRoute);
    }
    None
}

/// Software that provides a virtual route on this platform.
#[derive(Clone, Debug, Serialize)]
pub struct Provider {
    pub name: &'static str,
    pub url: &'static str,
    pub licence: &'static str,
    pub note: &'static str,
    /// Voxform can fetch the official package and open its setup.
    pub setup: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlatformInfo {
    pub os: &'static str,
    /// Whether Voxform can create the virtual microphone itself.
    pub can_manage: bool,
    /// Whether Voxform can become the system's default microphone while it is on.
    pub can_be_default: bool,
    /// How far this platform has been tested by the project.
    pub support: &'static str,
    pub providers: Vec<Provider>,
}

pub fn info() -> PlatformInfo {
    #[cfg(target_os = "windows")]
    return PlatformInfo {
        os: "windows",
        can_manage: false,
        can_be_default: true,
        support: "primary",
        providers: vec![
            Provider {
                name: "VB-CABLE",
                url: "https://vb-audio.com/Cable/",
                licence: "Donationware by VB-Audio, not part of Voxform",
                note: "Adds one virtual cable.",
                setup: true,
            },
            Provider {
                name: "Voicemeeter",
                url: "https://vb-audio.com/Voicemeeter/",
                licence: "Donationware by VB-Audio, not part of Voxform",
                note: "A virtual mixer. Choose this if you already use it.",
                setup: false,
            },
        ],
    };
    #[cfg(target_os = "macos")]
    return PlatformInfo {
        os: "macos",
        can_manage: false,
        can_be_default: false,
        support: "untested",
        providers: vec![Provider {
            name: "BlackHole 2ch",
            url: "https://existential.audio/blackhole/",
            licence: "GPL-3.0, separate download",
            note: "Open-source loopback driver.",
            setup: false,
        }],
    };
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let pulse = managed::available();
        PlatformInfo { os: "linux", can_manage: pulse, can_be_default: pulse, support: "experimental", providers: vec![] }
    }
}

pub const MANAGED_SINK: &str = "voxform_route";
pub const MANAGED_SOURCE: &str = "voxform_mic";
pub const MANAGED_SINK_LABEL: &str = "Voxform Route";
const MANAGED_SINK_LABEL_NORM: &str = "voxform route";
pub const MANAGED_SOURCE_LABEL: &str = "Voxform Microphone";

/// Virtual microphone owned by Voxform, through PulseAudio or PipeWire's compatible server.
///
/// Nothing is written to system configuration: the modules live in the running sound server and
/// disappear at logout, or when [`managed::remove`] is called.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub mod managed {
    use super::*;
    use std::process::Command;

    pub(crate) fn pactl(args: &[&str]) -> Result<String, String> {
        let out = Command::new("pactl").env("LC_ALL", "C").args(args).output().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                "pactl is not installed (package pulseaudio-utils)".to_string()
            } else {
                e.to_string()
            }
        })?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn available() -> bool {
        pactl(&["info"]).is_ok()
    }

    fn modules() -> Vec<(String, String)> {
        pactl(&["list", "short", "modules"])
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t');
                Some((f.next()?.to_string(), format!("{} {}", f.next()?, f.next().unwrap_or(""))))
            })
            .collect()
    }

    fn ours() -> Vec<(String, String)> {
        modules()
            .into_iter()
            .filter(|(_, d)| d.contains(&format!("sink_name={MANAGED_SINK}")) || d.contains(&format!("source_name={MANAGED_SOURCE}")))
            .collect()
    }

    pub fn exists() -> bool {
        ours().len() >= 2
    }

    /// Creates the sink/source pair. Calling it again is harmless.
    pub fn create() -> Result<(), String> {
        if exists() {
            return Ok(());
        }
        remove()?;
        pactl(&[
            "load-module",
            "module-null-sink",
            &format!("sink_name={MANAGED_SINK}"),
            "rate=48000",
            &format!("sink_properties=\"device.description='{MANAGED_SINK_LABEL}'\""),
        ])?;
        let r = pactl(&[
            "load-module",
            "module-remap-source",
            &format!("master={MANAGED_SINK}.monitor"),
            &format!("source_name={MANAGED_SOURCE}"),
            &format!("source_properties=\"device.description='{MANAGED_SOURCE_LABEL}'\""),
        ]);
        if let Err(e) = r {
            let _ = remove();
            return Err(e);
        }
        Ok(())
    }

    /// Unloads only the modules that carry Voxform's names.
    pub fn remove() -> Result<(), String> {
        for (id, _) in ours().iter().rev() {
            pactl(&["unload-module", id])?;
        }
        Ok(())
    }
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
pub mod managed {
    const WHY: &str = "Voxform cannot create a virtual microphone on this system without a signed driver. Install a virtual cable instead.";
    pub fn available() -> bool {
        false
    }
    pub fn exists() -> bool {
        false
    }
    pub fn create() -> Result<(), String> {
        Err(WHY.into())
    }
    pub fn remove() -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN_IN: [&str; 4] = [
        "Microphone (Yeti Stereo Microphone)",
        "CABLE Output (VB-Audio Virtual Cable)",
        "CABLE-A Output (VB-Audio Cable A)",
        "Voicemeeter Out B1 (VB-Audio Voicemeeter VAIO)",
    ];

    #[test]
    fn pairs_cables_with_their_recording_side() {
        let cases = [
            ("CABLE Input (VB-Audio Virtual Cable)", "VB-CABLE", WIN_IN[1]),
            ("CABLE In 16 Ch (VB-Audio Virtual Cable)", "VB-CABLE", WIN_IN[1]),
            // What Windows Server 2025 calls it right after the setup of October 2026.
            ("Speakers (VB-Audio Virtual Cable)", "VB-CABLE", WIN_IN[1]),
            ("CABLE-A Input (VB-Audio Cable A)", "VB-CABLE", WIN_IN[2]),
            ("Voicemeeter Input (VB-Audio Voicemeeter VAIO)", "Voicemeeter", WIN_IN[3]),
        ];
        for (out, product, capture) in cases {
            let v = classify(out).unwrap();
            assert_eq!(v.product, product);
            assert_eq!(v.capture_among(WIN_IN), Some(capture), "{out}");
        }
        assert_eq!(
            classify("Line 1 (Virtual Audio Cable)").unwrap().capture_among(["Line 1 (Virtual Audio Cable)"]),
            Some("Line 1 (Virtual Audio Cable)")
        );
    }

    #[test]
    fn ordinary_devices_are_not_virtual() {
        for n in ["Speakers (Realtek(R) Audio)", "Headphones (WH-1000XM5)", "HDMI Output", "Cable Television Input"] {
            assert_eq!(classify(n), None, "{n}");
        }
        assert!(!is_virtual_capture(WIN_IN[0]));
        assert!(is_virtual_capture(WIN_IN[1]));
    }

    #[test]
    fn feedback_combinations_are_refused() {
        let route = Some("CABLE Input (VB-Audio Virtual Cable)");
        assert_eq!(conflict(Some(WIN_IN[1]), route, None), Some(Conflict::MicIsRoute));
        assert_eq!(conflict(Some(WIN_IN[0]), route, None), None);
        assert_eq!(conflict(Some(WIN_IN[2]), route, None), None, "a different cable is fine");
        assert_eq!(conflict(Some(WIN_IN[0]), route, route), Some(Conflict::MonitorIsRoute));
        assert_eq!(conflict(Some("Voxform Microphone"), Some("Voxform Route"), None), Some(Conflict::MicIsRoute));
        assert_eq!(conflict(Some("Monitor of Built-in Audio"), Some("Built-in Audio"), None), Some(Conflict::MicIsRoute));
        assert_eq!(conflict(Some(WIN_IN[1]), None, None), None);
    }
}
