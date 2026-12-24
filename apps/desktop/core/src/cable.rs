//! Sets up VB-CABLE, the virtual cable by VB-Audio, when the user asks for it.
//!
//! Voxform neither contains nor modifies it. It fetches the official package from VB-Audio, checks
//! that it is exactly the one this version of Voxform was tested with, and opens VB-Audio's own
//! setup. Windows asks for permission, and the user confirms the installation there.

use crate::{
    everywhere::raw,
    packs::{hex, Fetch},
    store, Res,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    path::{Path, PathBuf},
};
use voxform_audio::{DeviceInfo, DeviceList};
use voxform_platform::defaults::{Defaults, Flow};

pub const URL: &str = "https://download.vb-audio.com/Download_CABLE/VBCABLE_Driver_Pack46.zip";
pub const SIZE: u64 = 1_324_680;
pub const SHA256: &str = "bc44e8974191a5a2427d6c979e2dab08dbb09925f3f435dfa2f0ba3e45b6eb90";
const SETUP: &str = "VBCABLE_Setup_x64.exe";
const PRODUCT: &str = "VB-CABLE";
/// What the unpacked package may take up. It is known; this only limits the damage of a mistake.
const MAX_UNPACKED: u64 = 32 * 1024 * 1024;

pub fn fetch(net: &dyn Fetch) -> Res<Vec<u8>> {
    let zip = net.get(URL, SIZE).map_err(|_| {
        "VB-CABLE could not be downloaded from vb-audio.com. Check your connection, or get it from their page yourself.".to_string()
    })?;
    if hex(Sha256::digest(&zip)) != SHA256 {
        return Err("VB-Audio offers another package than the one Voxform was tested with, so Voxform does not start it. Please get VB-CABLE from their page.".into());
    }
    Ok(zip)
}

/// Unpacks into a new folder and returns the setup program.
pub fn unpack(zip: &[u8], dir: &Path) -> Res<PathBuf> {
    let bad = |e: &dyn std::fmt::Display| format!("VB-CABLE could not be unpacked: {e}");
    let mut z = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| bad(&e))?;
    std::fs::create_dir_all(dir).map_err(|e| bad(&e))?;
    let mut left = MAX_UNPACKED;
    for i in 0..z.len() {
        let f = z.by_index(i).map_err(|e| bad(&e))?;
        // The package is flat. Anything else is not the package.
        let name = f.name().map_err(|e| bad(&e))?.into_owned();
        if name.is_empty() || name.contains(['/', '\\', ':']) || name.starts_with('.') {
            return Err(bad(&"unexpected file name"));
        }
        let mut data = Vec::new();
        f.take(left + 1).read_to_end(&mut data).map_err(|e| bad(&e))?;
        left = left.checked_sub(data.len() as u64).ok_or_else(|| bad(&"too large"))?;
        std::fs::write(dir.join(name), data).map_err(|e| bad(&e))?;
    }
    let setup = dir.join(SETUP);
    setup.is_file().then_some(setup).ok_or_else(|| bad(&"the setup program is missing"))
}

/// The playback side Voxform should use, once the far end exists too. The twin with sixteen channels
/// leads to the same place, but costs more.
pub fn find(list: &DeviceList) -> Option<&DeviceInfo> {
    let all = || list.outputs.iter().filter(|d| d.virtual_route == Some(PRODUCT) && d.capture.is_some());
    all().find(|d| !d.name.contains("16")).or_else(|| all().next())
}

/// Windows makes a new device the default one, so after setting up a cable all music would disappear
/// into it. This remembers the devices from before, also across the restart the setup may need.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Before {
    playback: Vec<String>,
    recording: Vec<String>,
}

impl Before {
    fn file(dir: &Path) -> PathBuf {
        dir.join("before-cable.json")
    }

    pub fn load(dir: &Path) -> Option<Self> {
        match store::load(&Self::file(dir), |_| ()) {
            store::Loaded::Ok(b) => Some(b),
            _ => None,
        }
    }

    pub fn note(dir: &Path, os: &dyn Defaults) -> Res<Self> {
        let b = Self { playback: os.get(Flow::Playback)?, recording: os.get(Flow::Recording)? };
        store::save(&Self::file(dir), &b)?;
        Ok(b)
    }

    /// Changes only what now points at the cable.
    pub fn restore(&self, dir: &Path, os: &dyn Defaults, list: &DeviceList) {
        let cable = |id: &str| {
            list.outputs.iter().any(|d| d.virtual_route == Some(PRODUCT) && raw(&d.id) == id)
                || list.inputs.iter().any(|d| d.loopback && raw(&d.id) == id)
        };
        for (flow, old) in [(Flow::Playback, &self.playback), (Flow::Recording, &self.recording)] {
            let now = os.get(flow).unwrap_or_default();
            for (role, (now, old)) in now.iter().zip(old).enumerate() {
                if now != old && !old.is_empty() && cable(now) {
                    let _ = os.set(flow, role, old);
                }
            }
        }
        Self::forget(dir);
    }

    pub fn forget(dir: &Path) {
        let _ = std::fs::remove_file(Self::file(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Gives(Vec<u8>);
    impl Fetch for Gives {
        fn get(&self, url: &str, limit: u64) -> Res<Vec<u8>> {
            assert_eq!((url, limit), (URL, SIZE));
            Ok(self.0.clone())
        }
    }

    fn package(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    #[test]
    fn another_package_is_refused() {
        let e = fetch(&Gives(package(&[(SETUP, b"something else")]))).unwrap_err();
        assert!(e.contains("does not start it"), "{e}");
    }

    #[test]
    fn unpacks_only_a_flat_package_with_the_setup_in_it() {
        let dir = std::env::temp_dir().join(format!("voxform-cable-{}", std::process::id()));
        let exe = unpack(&package(&[("readme.txt", b"hello"), (SETUP, b"MZ")]), &dir.join("good")).unwrap();
        assert_eq!(std::fs::read(exe).unwrap(), b"MZ");
        for bad in ["../evil.exe", "sub/evil.exe", "C:evil.exe", "..\\evil.exe", "/evil.exe"] {
            assert!(unpack(&package(&[(bad, b"x"), (SETUP, b"MZ")]), &dir.join("bad")).is_err(), "{bad}");
        }
        assert!(!dir.join("evil.exe").exists());
        assert!(unpack(&package(&[("readme.txt", b"hello")]), &dir.join("none")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn devices_from_before_come_back_only_where_the_cable_took_their_place() {
        use std::sync::Mutex;
        struct Fake(Mutex<[Vec<String>; 2]>);
        impl Defaults for Fake {
            fn get(&self, flow: Flow) -> Res<Vec<String>> {
                Ok(self.0.lock().unwrap()[flow as usize].clone())
            }
            fn set(&self, flow: Flow, role: usize, id: &str) -> Res {
                self.0.lock().unwrap()[flow as usize][role] = id.into();
                Ok(())
            }
            fn remind(&self, _: Option<&Path>) {}
        }
        let ids = |x: [&str; 3]| x.map(String::from).to_vec();
        let device = |id: &str, name: &str, route: Option<&'static str>, far: bool| DeviceInfo {
            id: format!("wasapi:{id}"),
            name: name.into(),
            is_default: false,
            virtual_route: route,
            capture: route.map(|_| "CABLE Output".into()),
            loopback: far,
            managed: false,
        };
        let list = DeviceList {
            inputs: vec![device("mic", "Mic", None, false), device("out", "CABLE Output", None, true)],
            outputs: vec![
                device("in16", "CABLE In 16 Ch", Some(PRODUCT), false),
                device("in", "CABLE Input", Some(PRODUCT), false),
                device("phones", "Headphones", None, false),
                device("tv", "TV", None, false),
            ],
        };
        assert_eq!(find(&list).unwrap().name, "CABLE Input");
        let dir = std::env::temp_dir().join(format!("voxform-before-{}", std::process::id()));
        let os = Fake(Mutex::new([ids(["phones"; 3]), ids(["mic"; 3])]));
        Before::note(&dir, &os).unwrap();
        // Windows restarts. The cable has taken over, except for calls, which the user moved to the TV.
        *os.0.lock().unwrap() = [ids(["in", "in", "tv"]), ids(["out"; 3])];
        Before::load(&dir).unwrap().restore(&dir, &os, &list);
        assert_eq!(*os.0.lock().unwrap(), [ids(["phones", "phones", "tv"]), ids(["mic"; 3])]);
        assert!(Before::load(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The real package from the real server. CI runs it on Windows before the setup.
    #[test]
    #[ignore = "needs the internet"]
    fn the_official_package_is_still_the_tested_one() {
        let dir = std::env::temp_dir().join("voxform-vb-cable-test");
        let _ = std::fs::remove_dir_all(&dir);
        let exe = unpack(&fetch(&crate::packs::Https).unwrap(), &dir).unwrap();
        println!("unpacked to {}", exe.display());
    }
}
