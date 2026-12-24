//! Presets from three places: bundled, installed packs, and the user's own.

use crate::{packs::Pack, store, Res};
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::PathBuf};
use voxform_dsp::{library, trace, Kind, Preset};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Bundled,
    /// From a reviewed Voxform pack.
    Official,
    /// From a pack file the user imported.
    Community,
    User,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub preset: Preset,
    pub origin: Origin,
    pub pack: Option<String>,
    trace: Vec<i8>,
}

/// What the interface needs to list a preset.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub description: String,
    pub category: String,
    pub tags: Vec<String>,
    pub author: String,
    pub license: String,
    pub attribution: Option<String>,
    pub version: String,
    pub experimental: bool,
    pub origin: Origin,
    pub pack: Option<String>,
    pub stages: Vec<String>,
    pub trace: Vec<i8>,
}

pub struct Library {
    dir: PathBuf,
    order: Vec<String>,
    entries: BTreeMap<String, Entry>,
    /// Bumped on every change so that windows know when to reload.
    pub revision: u64,
}

fn version(v: &str) -> [u32; 3] {
    let mut p = v.split('.').map(|x| x.parse().unwrap_or(0));
    [p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0)]
}

pub fn slug(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() {
        "voice".into()
    } else {
        s.chars().take(40).collect::<String>().trim_matches('-').into()
    }
}

impl Library {
    /// `dir` holds the user's presets, one file each.
    pub fn load(dir: PathBuf, packs: &[Pack]) -> Self {
        let mut l = Self { dir, order: vec![], entries: BTreeMap::new(), revision: 1 };
        for p in library::bundled() {
            l.put(p, Origin::Bundled, None);
        }
        for p in packs {
            l.add_pack(p);
        }
        let mut files: Vec<_> = fs::read_dir(&l.dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        for f in files.iter().filter(|f| f.extension().is_some_and(|e| e == "json")) {
            // An unreadable file stays on disk untouched and is simply not listed.
            if let Some(p) = fs::read_to_string(f).ok().and_then(|t| Preset::parse(&t).ok()).filter(|p| p.id.starts_with("user.")) {
                l.put(p, Origin::User, None);
            }
        }
        l
    }

    fn put(&mut self, preset: Preset, origin: Origin, pack: Option<String>) {
        let id = preset.id.clone();
        if !self.entries.contains_key(&id) {
            self.order.push(id.clone());
        }
        let trace = trace::trace(&preset);
        self.entries.insert(id, Entry { preset, origin, pack, trace });
        self.revision += 1;
    }

    /// Adds a pack's presets. A pack can update an existing preset only to a newer version, and a
    /// community pack can never replace something bundled or official.
    pub fn add_pack(&mut self, pack: &Pack) {
        let origin = if pack.official { Origin::Official } else { Origin::Community };
        for p in &pack.presets {
            let allowed = match self.entries.get(&p.id) {
                None => true,
                Some(e) => {
                    let trusted = matches!(e.origin, Origin::Bundled | Origin::Official);
                    version(&p.version) > version(&e.preset.version) && (pack.official || !trusted) && e.origin != Origin::User
                }
            };
            if allowed && !p.id.starts_with("user.") {
                self.put(p.clone(), origin, Some(pack.id.clone()));
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Preset> {
        self.entries.get(id).map(|e| &e.preset)
    }
    pub fn origin(&self, id: &str) -> Option<Origin> {
        self.entries.get(id).map(|e| e.origin)
    }

    pub fn cards(&self) -> Vec<Card> {
        self.order
            .iter()
            .filter_map(|id| self.entries.get(id))
            .map(|e| {
                let p = &e.preset;
                Card {
                    id: p.id.clone(),
                    kind: p.kind,
                    name: p.name.clone(),
                    description: p.description.clone(),
                    category: p.category.clone(),
                    tags: p.tags.clone(),
                    author: p.author.clone(),
                    license: p.license.clone(),
                    attribution: p.attribution.clone(),
                    version: p.version.clone(),
                    experimental: p.experimental,
                    origin: e.origin,
                    pack: e.pack.clone(),
                    stages: p.chain.iter().filter(|s| s.enabled).map(|s| s.stage.clone()).collect(),
                    trace: e.trace.clone(),
                }
            })
            .collect()
    }

    /// Voices in library order, for "next" and "previous".
    pub fn voices(&self) -> impl Iterator<Item = &str> {
        self.order.iter().filter(|id| self.entries.get(*id).is_some_and(|e| e.preset.kind == Kind::Voice)).map(|s| s.as_str())
    }

    fn free_id(&self, name: &str) -> String {
        let base = format!("user.{}", slug(name));
        if !self.entries.contains_key(&base) {
            return base;
        }
        (2..).map(|n| format!("{base}-{n}")).find(|i| !self.entries.contains_key(i)).unwrap()
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{}.json", id.trim_start_matches("user.")))
    }

    /// Saves a preset as the user's own. Only ids that already belong to the user are overwritten;
    /// anything else becomes a new preset. Returns the id.
    pub fn save(&mut self, mut p: Preset) -> Res<String> {
        p.name = p.name.trim().into();
        if self.origin(&p.id) != Some(Origin::User) {
            p.id = self.free_id(&p.name);
        }
        let issues = p.validate();
        if !issues.is_empty() {
            return Err(issues.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("\n"));
        }
        store::write(&self.path(&p.id), &p.to_json())?;
        let id = p.id.clone();
        self.put(p, Origin::User, None);
        Ok(id)
    }

    pub fn delete(&mut self, id: &str) -> Res {
        if self.origin(id) != Some(Origin::User) {
            return Err("Only your own presets can be deleted.".into());
        }
        let path = self.path(id);
        if path.exists() {
            fs::remove_file(path).map_err(|e| format!("Could not delete the preset: {e}"))?;
        }
        self.entries.remove(id);
        self.order.retain(|i| i != id);
        self.revision += 1;
        Ok(())
    }

    /// Reads a preset file from someone else and stores it as the user's own.
    pub fn import(&mut self, json: &str) -> Res<String> {
        let mut p = Preset::parse(json).map_err(|e| {
            format!("This is not a valid preset.\n{}", e.iter().take(6).map(|i| i.to_string()).collect::<Vec<_>>().join("\n"))
        })?;
        if p.kind == Kind::Timeline {
            return Err("Timeline curves can only come from packs.".into());
        }
        p.id = String::new();
        self.save(p)
    }

    pub fn remove_all_user(&mut self) -> Res {
        let ids: Vec<String> = self.entries.values().filter(|e| e.origin == Origin::User).map(|e| e.preset.id.clone()).collect();
        ids.iter().try_for_each(|i| self.delete(i))
    }
}
