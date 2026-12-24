//! Makes Voxform the system's default microphone while the voice changer is on, so that every
//! application that uses the default one follows without being set up.
//!
//! The previous microphone is written to a file before anything is changed. It comes back when the
//! voice changer or this option is switched off, when Voxform is closed or uninstalled, and at the
//! next start or login if Voxform could not do it itself.

use crate::{store, Res};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use voxform_audio::{DeviceInfo, DeviceList};
use voxform_platform::defaults::{Defaults, Flow::Recording, System};

const FILE: &str = "default-microphone.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    #[default]
    Off,
    /// Switched on, but the voice changer is not, or the route is not open yet.
    Waiting,
    On {
        device: String,
    },
    /// The user picked another default microphone in the meantime. Voxform does not argue.
    Changed,
    Failed {
        message: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Held {
    ours: String,
    /// What people see in the other application.
    name: String,
    /// One id per role.
    before: Vec<String>,
    /// Recording devices that existed when Voxform took over.
    known: Vec<String>,
}

pub struct Everywhere {
    dir: PathBuf,
    os: Box<dyn Defaults>,
    held: Option<Held>,
    /// The route this was last tried with, so that a failure is not repeated four times a second.
    tried: Option<String>,
    checked: Option<Instant>,
    closed: bool,
    pub state: State,
    /// Tells `--release-microphone` that Voxform is running. Released by the system in any case.
    _lock: Option<File>,
}

/// The engine puts `wasapi:` or `pulseaudio:` in front of the system's id.
pub fn raw(id: &str) -> &str {
    id.split_once(':').map_or(id, |i| i.1)
}

fn lock(dir: &Path) -> Option<File> {
    std::fs::create_dir_all(dir).ok()?;
    let f = File::options().create(true).truncate(false).write(true).open(dir.join("running.lock")).ok()?;
    f.try_lock().ok().map(|_| f)
}

impl Everywhere {
    pub fn new(dir: PathBuf, os: Box<dyn Defaults>) -> Self {
        let held = match store::load(&dir.join(FILE), |_| ()) {
            store::Loaded::Ok(h) => Some(h),
            _ => None,
        };
        Self { _lock: lock(&dir), dir, os, held, tried: None, checked: None, closed: false, state: State::Off }
    }

    /// True when this route has been dealt with, successfully or not.
    pub fn settled(&self, route: &str) -> bool {
        self.closed || self.tried.as_deref() == Some(route)
    }

    /// The microphone Voxform has to be told by name: with "system default" it would hear itself.
    pub fn real_microphone<'a>(&self, list: &'a DeviceList) -> Option<&'a DeviceInfo> {
        let now = self.held.as_ref().map(|h| h.before.clone()).or_else(|| self.os.get(Recording).ok()).unwrap_or_default();
        let real = |id: &str| list.inputs.iter().find(|d| !d.loopback && raw(&d.id) == id);
        now.iter().find_map(|id| real(id)).or_else(|| list.inputs.iter().find(|d| !d.loopback))
    }

    /// Makes the far end of `route` the default microphone. `mic` is what Voxform listens to.
    pub fn take(&mut self, route: &str, ours: Option<(&str, &str)>, mic: Option<&str>, list: &DeviceList) {
        self.state = match ours.map(|(id, name)| self.try_take(raw(id), name, mic, list)) {
            Some(Ok(device)) => State::On { device },
            Some(Err(message)) => State::Failed { message },
            None => {
                self.release(mic);
                State::Failed { message: "The chosen route is not a virtual cable, so no application can use it as a microphone.".into() }
            }
        };
        self.tried = Some(route.into());
        self.checked = Some(Instant::now());
    }

    fn try_take(&mut self, ours: &str, name: &str, mic: Option<&str>, list: &DeviceList) -> Res<String> {
        let before = match self.held.take() {
            // Left over from a crash, or the user chose another cable: what was there first counts.
            Some(h) => h.before,
            None => self.os.get(Recording)?,
        };
        // Going back to the cable would leave applications with silence once Voxform is off.
        let before =
            before.into_iter().map(|id| if id.is_empty() || id == ours { mic.map(raw).unwrap_or(&id).into() } else { id }).collect();
        let known = list.inputs.iter().map(|d| raw(&d.id).to_string()).collect();
        let held = Held { ours: ours.into(), name: name.into(), before, known };
        // Without a note of the old state nothing is changed.
        store::save(&self.dir.join(FILE), &held)?;
        self.os.remind(Some(&self.dir));
        let roles = held.before.len();
        self.held = Some(held);
        let all = (0..roles).try_for_each(|r| self.os.set(Recording, r, ours)).and_then(|_| self.os.get(Recording));
        match all {
            Ok(now) if now.iter().all(|id| id == ours) => Ok(name.into()),
            other => {
                self.release(mic);
                Err(format!(
                    "The system did not accept the new default microphone{}",
                    other.err().map_or(".".to_string(), |e| format!(": {e}"))
                ))
            }
        }
    }

    /// True once a second, when [`Self::check`] is worth its cost.
    pub fn due(&mut self) -> bool {
        let due = !self.closed && self.checked.is_none_or(|t| t.elapsed() >= Duration::from_secs(1));
        if due {
            self.checked = Some(Instant::now());
        }
        due
    }

    /// Looks whether somebody else changed the default microphone.
    pub fn check(&mut self, list: impl FnOnce() -> DeviceList) {
        let Some(h) = &mut self.held else { return };
        let Ok(now) = self.os.get(Recording) else { return };
        let on = State::On { device: h.name.clone() };
        if now.iter().all(|id| *id == h.ours) {
            self.state = on;
            return;
        }
        if self.state == State::Changed {
            return;
        }
        // Windows likes to switch to a headset that was just plugged in. That was not the user's
        // decision, and the people listening would suddenly hear the real voice.
        let fresh = now.iter().all(|id| *id == h.ours || (!id.is_empty() && !h.known.contains(id)));
        if !fresh {
            self.state = State::Changed;
            return;
        }
        h.known.extend(list().inputs.iter().map(|d| raw(&d.id).to_string()));
        h.known.extend(now.iter().cloned());
        let ours = h.ours.clone();
        for (r, id) in now.iter().enumerate().filter(|(_, id)| **id != ours) {
            // It is what the system would use without Voxform.
            h.before[r] = id.clone();
        }
        let _ = store::save(&self.dir.join(FILE), h);
        let back = (0..now.len()).try_for_each(|r| self.os.set(Recording, r, &ours));
        self.state = if back.is_ok() { on } else { State::Changed };
    }

    /// Puts the old default microphone back, unless the user has chosen another one since.
    pub fn release(&mut self, mic: Option<&str>) {
        self.tried = None;
        let Some(h) = self.held.take() else { return };
        for (r, id) in self.os.get(Recording).unwrap_or_default().iter().enumerate().filter(|(_, id)| **id == h.ours) {
            let old = h.before.get(r).filter(|b| !b.is_empty() && *b != id);
            // A device that was unplugged in the meantime cannot be the default. Then the
            // microphone Voxform used is the best guess.
            let _ = old.map_or(Err(String::new()), |b| self.os.set(Recording, r, b)).or_else(|_| match mic.map(raw) {
                Some(m) if m != id => self.os.set(Recording, r, m),
                _ => Ok(()),
            });
        }
        let _ = std::fs::remove_file(self.dir.join(FILE));
        self.os.remind(None);
    }

    pub fn close(&mut self, mic: Option<&str>) {
        self.release(mic);
        self.closed = true;
    }
}

/// `voxform-desktop --release-microphone <data folder>`: for the uninstaller, and for the first login
/// after the computer went down with Voxform running. Does nothing while Voxform is open.
pub fn release_left_over(dir: &Path) {
    if dir.join(FILE).is_file() {
        let mut e = Everywhere::new(dir.into(), Box::new(System));
        if e._lock.is_some() {
            e.release(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use voxform_platform::defaults::Flow;

    /// A system with three roles. Devices whose name starts with "gone" cannot be selected.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<(Vec<String>, bool, bool)>>);
    impl Fake {
        fn new(ids: [&str; 3]) -> Self {
            Self(Arc::new(Mutex::new((ids.map(String::from).to_vec(), false, false))))
        }
        fn now(&self) -> Vec<String> {
            self.0.lock().unwrap().0.clone()
        }
        fn pick(&self, id: &str) {
            self.0.lock().unwrap().0 = vec![id.into(); 3];
        }
        fn reminded(&self) -> bool {
            self.0.lock().unwrap().1
        }
        fn refuse(&self) {
            self.0.lock().unwrap().2 = true;
        }
    }
    impl Defaults for Fake {
        fn get(&self, flow: Flow) -> Res<Vec<String>> {
            assert_eq!(flow, Recording);
            Ok(self.now())
        }
        fn set(&self, _: Flow, role: usize, id: &str) -> Res {
            let mut s = self.0.lock().unwrap();
            if s.2 || id.starts_with("gone") {
                return Err("no such device".into());
            }
            s.0[role] = id.into();
            Ok(())
        }
        fn remind(&self, dir: Option<&Path>) {
            self.0.lock().unwrap().1 = dir.is_some();
        }
    }

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let d = std::env::temp_dir().join(format!("voxform-everywhere-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            Self(d)
        }
        fn open(&self, os: &Fake) -> Everywhere {
            Everywhere::new(self.0.clone(), Box::new(os.clone()))
        }
        fn noted(&self) -> bool {
            self.0.join(FILE).exists()
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn list(ids: &[&str]) -> DeviceList {
        let inputs = ids
            .iter()
            .map(|id| DeviceInfo {
                id: format!("wasapi:{id}"),
                name: id.to_string(),
                is_default: false,
                virtual_route: None,
                capture: None,
                loopback: id.starts_with("cable"),
                managed: false,
            })
            .collect();
        DeviceList { inputs, outputs: vec![] }
    }

    const CABLE: Option<(&str, &str)> = Some(("wasapi:cable", "CABLE Output"));
    const MIC: Option<&str> = Some("wasapi:mic");
    fn on() -> State {
        State::On { device: "CABLE Output".into() }
    }

    #[test]
    fn every_role_follows_and_goes_back() {
        let (d, os) = (Dir::new("roles"), Fake::new(["mic", "mic", "headset"]));
        let mut e = d.open(&os);
        let l = list(&["mic", "headset", "cable"]);
        assert_eq!(e.real_microphone(&l).unwrap().name, "mic");
        e.take("r", CABLE, MIC, &l);
        assert_eq!((e.state.clone(), os.now()), (on(), vec!["cable".to_string(); 3]));
        assert!(e.settled("r") && !e.settled("another") && d.noted() && os.reminded());
        e.release(MIC);
        assert_eq!(os.now(), ["mic", "mic", "headset"]);
        assert!(!d.noted() && !os.reminded() && !e.settled("r"));
    }

    #[test]
    fn a_crash_is_repaired_by_the_next_start() {
        let (d, os) = (Dir::new("crash"), Fake::new(["mic"; 3]));
        let mut e = d.open(&os);
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        drop(e);
        // Voxform is on again: the cable must not be taken for the user's own microphone.
        let mut e = d.open(&os);
        assert_eq!(e.real_microphone(&list(&["other", "mic", "cable"])).unwrap().name, "mic");
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        assert_eq!(e.state, on());
        drop(e);
        d.open(&os).release(MIC);
        assert_eq!(os.now(), ["mic"; 3]);
    }

    #[test]
    fn a_choice_of_the_user_stands() {
        let (d, os) = (Dir::new("choice"), Fake::new(["mic"; 3]));
        let mut e = d.open(&os);
        let l = list(&["mic", "headset", "cable"]);
        e.take("r", CABLE, MIC, &l);
        os.pick("headset");
        e.check(|| l.clone());
        assert_eq!((e.state.clone(), os.now()), (State::Changed, vec!["headset".to_string(); 3]));
        e.release(MIC);
        assert_eq!(os.now(), ["headset"; 3]);
    }

    #[test]
    fn a_new_headset_does_not_put_the_real_voice_on_air() {
        let (d, os) = (Dir::new("plugged"), Fake::new(["mic"; 3]));
        let mut e = d.open(&os);
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        os.pick("headset");
        let l = list(&["mic", "headset", "cable"]);
        e.check(|| l.clone());
        assert_eq!((e.state.clone(), os.now()), (on(), vec!["cable".to_string(); 3]));
        // Picking it again is a decision.
        os.pick("headset");
        e.check(|| l.clone());
        assert_eq!(e.state, State::Changed);
        os.pick("cable");
        e.check(|| l.clone());
        assert_eq!(e.state, on());
        e.release(MIC);
        assert_eq!(os.now(), ["headset"; 3], "what the system would use without Voxform");
    }

    #[test]
    fn never_leaves_a_silent_microphone_behind() {
        // The cable was the default already, as after its own setup.
        let (d, os) = (Dir::new("silent"), Fake::new(["cable", "cable", ""]));
        let mut e = d.open(&os);
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        e.release(MIC);
        assert_eq!(os.now(), ["mic"; 3]);
        // The old microphone is not connected any more.
        os.pick("gone");
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        e.close(MIC);
        assert_eq!(os.now(), ["mic"; 3]);
        assert!(e.settled("anything"), "closing is final");
    }

    #[test]
    fn a_refusal_changes_nothing() {
        let (d, os) = (Dir::new("refusal"), Fake::new(["mic"; 3]));
        let mut e = d.open(&os);
        os.refuse();
        e.take("r", CABLE, MIC, &list(&["mic", "cable"]));
        assert!(matches!(&e.state, State::Failed { message } if message.contains("no such device")), "{:?}", e.state);
        assert_eq!(os.now(), ["mic"; 3]);
        assert!(!d.noted() && !os.reminded() && e.settled("r"));
        e.take("speakers", None, MIC, &list(&["mic", "cable"]));
        assert!(matches!(&e.state, State::Failed { message } if message.contains("not a virtual cable")));
    }

    #[test]
    fn an_open_voxform_is_left_alone() {
        let d = Dir::new("lock");
        let e = d.open(&Fake::default());
        assert!(e._lock.is_some() && lock(&d.0).is_none());
        drop(e);
        assert!(lock(&d.0).is_some());
    }
}
