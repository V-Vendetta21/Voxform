//! Global shortcuts: which exist, which combinations are acceptable, and who already uses them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Actions that can have a global shortcut. Sounds use `sound:<id>`.
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("bypass", "Bypass on or off", "Ctrl+Shift+F9"),
    ("mute", "Mute or unmute output", "Ctrl+Shift+F10"),
    ("overlay", "Show or hide overlay", "Ctrl+Shift+F11"),
    ("overlay_click", "Overlay click-through", "Ctrl+Shift+F12"),
    ("previous", "Previous voice", "Ctrl+Shift+F7"),
    ("next", "Next voice", "Ctrl+Shift+F8"),
    ("stop_sounds", "Stop all sounds", "Ctrl+Shift+F6"),
    ("pin1", "Pinned voice 1", "Ctrl+Shift+F1"),
    ("pin2", "Pinned voice 2", "Ctrl+Shift+F2"),
    ("pin3", "Pinned voice 3", "Ctrl+Shift+F3"),
    ("pin4", "Pinned voice 4", "Ctrl+Shift+F4"),
    ("pin5", "Pinned voice 5", "Ctrl+Shift+F5"),
    ("normal", "Back to normal voice", ""),
    ("monitor", "Hear yourself on or off", ""),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub enabled: bool,
    /// Action to combination. Function keys with Ctrl+Shift by default: they never type anything,
    /// on any keyboard layout. Ctrl+Alt is avoided because it is AltGr on many keyboards.
    pub map: BTreeMap<String, String>,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self { enabled: true, map: ACTIONS.iter().filter(|a| !a.2.is_empty()).map(|a| (a.0.into(), a.2.into())).collect() }
    }
}

pub fn is_action(a: &str) -> bool {
    ACTIONS.iter().any(|x| x.0 == a) || a.strip_prefix("sound:").is_some_and(|n| n.parse::<u32>().is_ok())
}

impl Hotkeys {
    pub fn sanitized(mut self) -> Self {
        let mut used = std::collections::HashSet::new();
        self.map = std::mem::take(&mut self.map)
            .into_iter()
            .filter_map(|(a, k)| Some((a, normalize(&k).ok()?)))
            .filter(|(a, k)| is_action(a) && used.insert(k.clone()))
            .collect();
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Combo {
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
    key: String,
}

fn is_function(k: &str) -> bool {
    k.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| (1..=24).contains(&n))
}

/// Keys that do something harmless on their own and are often used for push-type controls.
fn is_media(k: &str) -> bool {
    matches!(k, "Pause" | "ScrollLock" | "MediaPlayPause" | "MediaStop" | "MediaTrackNext" | "MediaTrackPrevious")
}

fn known_key(k: &str) -> Option<String> {
    let k = k.trim();
    let up = k.to_uppercase();
    let one = |s: &str| (s.len() == 1).then(|| s.chars().next().unwrap());
    if let Some(c) = one(&up).or_else(|| up.strip_prefix("KEY").and_then(one)).filter(|c| c.is_ascii_uppercase()) {
        return Some(c.to_string());
    }
    if let Some(c) = one(&up).or_else(|| up.strip_prefix("DIGIT").and_then(one)).filter(|c| c.is_ascii_digit()) {
        return Some(c.to_string());
    }
    if is_function(&up) {
        return Some(up);
    }
    const NAMED: &[&str] = &[
        "ArrowUp",
        "ArrowDown",
        "ArrowLeft",
        "ArrowRight",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Insert",
        "Delete",
        "Space",
        "Enter",
        "Tab",
        "Backspace",
        "Minus",
        "Equal",
        "BracketLeft",
        "BracketRight",
        "Semicolon",
        "Quote",
        "Backquote",
        "Backslash",
        "Comma",
        "Period",
        "Slash",
        "Pause",
        "ScrollLock",
        "MediaPlayPause",
        "MediaStop",
        "MediaTrackNext",
        "MediaTrackPrevious",
        "Numpad0",
        "Numpad1",
        "Numpad2",
        "Numpad3",
        "Numpad4",
        "Numpad5",
        "Numpad6",
        "Numpad7",
        "Numpad8",
        "Numpad9",
        "NumpadAdd",
        "NumpadSubtract",
        "NumpadMultiply",
        "NumpadDivide",
        "NumpadDecimal",
    ];
    NAMED.iter().find(|n| n.eq_ignore_ascii_case(k)).map(|n| n.to_string())
}

fn parse(s: &str) -> Result<Combo, String> {
    let mut c = Combo { ctrl: false, alt: false, shift: false, meta: false, key: String::new() };
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_lowercase().as_str() {
            "ctrl" | "control" => c.ctrl = true,
            "alt" | "option" => c.alt = true,
            "shift" => c.shift = true,
            "super" | "meta" | "cmd" | "win" => c.meta = true,
            _ if !c.key.is_empty() => return Err("Use one key together with modifiers.".into()),
            _ => c.key = known_key(part).ok_or_else(|| format!("\"{part}\" cannot be used in a global shortcut."))?,
        }
    }
    if c.key.is_empty() {
        return Err("Add a key to the modifiers.".into());
    }
    Ok(c)
}

/// Canonical spelling, or the reason why the combination is refused.
pub fn normalize(s: &str) -> Result<String, String> {
    let c = parse(s)?;
    let strong = c.ctrl || c.alt || c.meta;
    if !strong && !is_function(&c.key) && !is_media(&c.key) {
        // Without this rule Voxform would swallow a letter everywhere, including in chats.
        return Err("Add Ctrl or Alt. A plain key would stop working for typing in every other application.".into());
    }
    let mut out = String::new();
    for (on, name) in [(c.ctrl, "Ctrl+"), (c.alt, "Alt+"), (c.shift, "Shift+"), (c.meta, "Super+")] {
        if on {
            out += name;
        }
    }
    Ok(out + &c.key)
}

/// Combinations that work but will probably annoy. Returns a warning.
pub fn caution(combo: &str) -> Option<String> {
    let c = parse(combo).ok()?;
    let mods = (c.ctrl, c.alt, c.shift, c.meta);
    let letterlike = c.key.len() == 1;
    if c.ctrl && c.alt && letterlike {
        return Some("On many keyboards Ctrl+Alt is the AltGr key and types characters with this combination.".into());
    }
    if mods == (true, false, false, false) && letterlike {
        return Some(
            "Most applications use Ctrl with a letter or digit, for example to copy or save. They will no longer receive it.".into(),
        );
    }
    if mods == (false, true, false, false) && matches!(c.key.as_str(), "F4" | "Tab" | "Space") {
        return Some("The system uses this combination for windows. It may not reach Voxform.".into());
    }
    if c.meta {
        return Some("The system reserves many combinations with this modifier. It may not reach Voxform.".into());
    }
    if mods == (false, false, false, false) && matches!(c.key.as_str(), "F1" | "F2" | "F3" | "F4" | "F5" | "F6" | "F11" | "F12") {
        return Some("Browsers and games often use this key on its own.".into());
    }
    None
}

/// Another action that already uses this combination.
pub fn owner<'a>(map: &'a BTreeMap<String, String>, combo: &str, except: &str) -> Option<&'a str> {
    map.iter().find(|(a, k)| a.as_str() != except && k.as_str() == combo).map(|(a, _)| a.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_is_canonical() {
        for (a, b) in [
            ("shift + control+KeyM", "Ctrl+Shift+M"),
            ("ctrl+shift+f9", "Ctrl+Shift+F9"),
            ("Alt+Digit3", "Alt+3"),
            ("F13", "F13"),
            ("ctrl+arrowleft", "Ctrl+ArrowLeft"),
            ("Pause", "Pause"),
        ] {
            assert_eq!(normalize(a).as_deref(), Ok(b));
        }
    }

    #[test]
    fn typing_is_never_captured() {
        for k in ["A", "Shift+A", "5", "Space", "Shift+Enter", "Numpad5", "Comma"] {
            assert!(normalize(k).unwrap_err().contains("Ctrl or Alt"), "{k}");
        }
        for k in ["", "Ctrl+", "Ctrl+Shift", "Ctrl+A+B", "Ctrl+Ü", "Ctrl+F99"] {
            assert!(normalize(k).is_err(), "{k}");
        }
    }

    #[test]
    fn defaults_are_valid_unique_and_quiet() {
        let h = Hotkeys::default();
        assert_eq!(h.clone().sanitized(), h, "no default is dropped");
        assert!(h.map.values().all(|k| caution(k).is_none()));
    }

    #[test]
    fn conflicts_and_cautions() {
        let h = Hotkeys::default();
        assert_eq!(owner(&h.map, "Ctrl+Shift+F9", "mute"), Some("bypass"));
        assert_eq!(owner(&h.map, "Ctrl+Shift+F9", "bypass"), None);
        assert!(caution("Ctrl+Alt+Q").unwrap().contains("AltGr"));
        assert!(caution("Ctrl+C").is_some() && caution("Alt+F4").is_some());
        let mut dup = h;
        dup.map.insert("mute".into(), "ctrl+shift+f9".into());
        assert_eq!(dup.sanitized().map.values().filter(|k| *k == "Ctrl+Shift+F9").count(), 1);
    }
}
