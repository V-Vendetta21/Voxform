//! The user's own sound files, copied into the app's folder so that a moved original cannot break
//! the board.

use crate::{hotkeys, store, Res};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
use voxform_audio::{sounds, sounds::Clip, ENGINE_RATE};
use voxform_dsp::{Play, SoundRoute};

const SCHEMA: u32 = 1;
pub const MAX_SOUNDS: usize = 300;
/// Decoded audio kept ready. Least recently used clips are dropped beyond this.
const CACHE_BYTES: usize = 192 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub id: u32,
    pub name: String,
    /// File name inside the sounds folder.
    pub file: String,
    pub tags: Vec<String>,
    pub favourite: bool,
    pub collection: Option<u32>,
    /// 0 to 1.5, on top of the board's volume.
    pub volume: f32,
    /// Seconds.
    pub start: f32,
    pub end: f32,
    pub route: SoundRoute,
    pub seconds: f32,
    /// Peaks for the trim view, 0 to 100.
    pub overview: Vec<u8>,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            file: String::new(),
            tags: vec![],
            favourite: false,
            collection: None,
            volume: 1.0,
            start: 0.0,
            end: 0.0,
            route: SoundRoute::Direct,
            seconds: 0.0,
            overview: vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: u32,
    pub name: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Board {
    schema: u32,
    next: u32,
    pub sounds: Vec<Sound>,
    pub collections: Vec<Collection>,
}

pub struct Soundboard {
    dir: PathBuf,
    pub board: Board,
    cache: Vec<(u32, Clip)>,
    pub revision: u64,
}

fn clean(name: &str, fallback: &str) -> String {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(60).collect();
    if n.is_empty() {
        fallback.into()
    } else {
        n
    }
}

impl Soundboard {
    pub fn load(dir: PathBuf) -> Self {
        let mut board = match store::load::<Board>(&dir.join("board.json"), |_| {}) {
            store::Loaded::Ok(b) => b,
            _ => Board::default(),
        };
        board.schema = SCHEMA;
        // File names come from a document that may have been edited; never leave the folder.
        board.sounds.retain(|s| Path::new(&s.file).components().count() == 1 && dir.join(&s.file).is_file());
        board.next = board.next.max(board.sounds.iter().map(|s| s.id).chain(board.collections.iter().map(|c| c.id)).max().unwrap_or(0) + 1);
        board.sounds.iter_mut().for_each(Sound::fix);
        Self { dir, board, cache: vec![], revision: 1 }
    }

    fn save(&mut self) -> Res {
        self.revision += 1;
        store::save(&self.dir.join("board.json"), &self.board)
    }

    fn id(&mut self) -> u32 {
        self.board.next += 1;
        self.board.next - 1
    }

    pub fn get(&self, id: u32) -> Option<&Sound> {
        self.board.sounds.iter().find(|s| s.id == id)
    }

    /// Decodes the file completely before copying it, so nothing broken gets onto the board.
    pub fn import(&mut self, path: &Path, collection: Option<u32>) -> Res<u32> {
        if self.board.sounds.len() >= MAX_SOUNDS {
            return Err(format!("The soundboard holds up to {MAX_SOUNDS} sounds."));
        }
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Sound");
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default();
        if !sounds::EXTENSIONS.contains(&ext.as_str()) {
            return Err(format!("{name}: this file type is not supported. Use WAV, MP3, FLAC, OGG, AIFF or M4A."));
        }
        let clip = sounds::load(path).map_err(|e| format!("{name}: {e}"))?;
        let id = self.id();
        let file = format!("{id}.{ext}");
        fs::create_dir_all(&self.dir)
            .and_then(|_| fs::copy(path, self.dir.join(&file)))
            .map_err(|e| format!("{name}: could not copy the file: {e}"))?;
        self.board.sounds.push(Sound {
            id,
            name: clean(name, "Sound"),
            file,
            collection: collection.filter(|c| self.board.collections.iter().any(|x| x.id == *c)),
            end: clip.seconds,
            seconds: clip.seconds,
            overview: clip.overview.iter().map(|p| (p * 100.0).min(100.0) as u8).collect(),
            ..Default::default()
        });
        self.remember(id, clip);
        self.save()?;
        Ok(id)
    }

    fn remember(&mut self, id: u32, clip: Clip) {
        self.cache.retain(|c| c.0 != id);
        self.cache.push((id, clip));
        let size = |c: &[(u32, Clip)]| c.iter().map(|c| c.1.data.len() * 4).sum::<usize>();
        while self.cache.len() > 1 && size(&self.cache) > CACHE_BYTES {
            self.cache.remove(0);
        }
    }

    /// Changes everything the user may edit; id, file and measured values stay.
    pub fn update(&mut self, mut new: Sound) -> Res {
        let known = |c: &u32| self.board.collections.iter().any(|x| x.id == *c);
        new.collection = new.collection.filter(known);
        let s = self.board.sounds.iter_mut().find(|s| s.id == new.id).ok_or("This sound no longer exists.")?;
        new.name = clean(&new.name, &s.name);
        (new.file, new.seconds, new.overview) = (s.file.clone(), s.seconds, s.overview.clone());
        new.fix();
        *s = new;
        self.save()
    }

    pub fn delete(&mut self, id: u32) -> Res {
        if let Some(i) = self.board.sounds.iter().position(|s| s.id == id) {
            let s = self.board.sounds.remove(i);
            self.cache.retain(|c| c.0 != id);
            let _ = fs::remove_file(self.dir.join(s.file));
            self.save()?;
        }
        Ok(())
    }

    pub fn reorder(&mut self, ids: &[u32]) -> Res {
        self.board.sounds.sort_by_key(|s| ids.iter().position(|i| *i == s.id).unwrap_or(usize::MAX));
        self.save()
    }

    pub fn add_collection(&mut self, name: &str) -> Res<u32> {
        let id = self.id();
        self.board.collections.push(Collection { id, name: clean(name, "Collection") });
        self.save()?;
        Ok(id)
    }

    pub fn rename_collection(&mut self, id: u32, name: &str) -> Res {
        if let Some(c) = self.board.collections.iter_mut().find(|c| c.id == id) {
            c.name = clean(name, &c.name);
        }
        self.save()
    }

    /// Sounds in it stay on the board.
    pub fn delete_collection(&mut self, id: u32) -> Res {
        self.board.collections.retain(|c| c.id != id);
        self.board.sounds.iter_mut().filter(|s| s.collection == Some(id)).for_each(|s| s.collection = None);
        self.save()
    }

    /// Prepares a clip for the engine, decoding it if needed.
    pub fn prepare(&mut self, id: u32) -> Res<Play> {
        let s = self.get(id).ok_or("This sound no longer exists.")?.clone();
        let clip = match self.cache.iter().position(|c| c.0 == id) {
            Some(i) => {
                let c = self.cache.remove(i);
                self.cache.push(c.clone());
                c.1
            }
            None => {
                let c = sounds::load(&self.dir.join(&s.file)).map_err(|e| format!("{}: {e}", s.name))?;
                self.remember(id, c.clone());
                c
            }
        };
        let at = |t: f32| (t * ENGINE_RATE) as usize;
        let len = clip.data.len();
        Ok(Play { id, start: at(s.start).min(len), end: at(s.end).min(len), gain: s.volume, route: s.route, data: Arc::clone(&clip.data) })
    }

    pub fn clear(&mut self) -> Res {
        for s in std::mem::take(&mut self.board.sounds) {
            let _ = fs::remove_file(self.dir.join(s.file));
        }
        self.board.collections.clear();
        self.cache.clear();
        self.save()
    }
}

impl Sound {
    fn fix(&mut self) {
        let ok = |v: f32, d: f32| if v.is_finite() { v } else { d };
        self.volume = ok(self.volume, 1.0).clamp(0.0, 1.5);
        self.seconds = ok(self.seconds, 0.0).max(0.0);
        self.start = ok(self.start, 0.0).clamp(0.0, (self.seconds - 0.05).max(0.0));
        self.end = ok(self.end, self.seconds).clamp((self.start + 0.05).min(self.seconds), self.seconds);
        self.tags = self.tags.iter().map(|t| clean(&t.to_lowercase(), "")).filter(|t| !t.is_empty()).take(8).collect();
        self.tags.dedup();
    }

    pub fn action(&self) -> String {
        let a = format!("sound:{}", self.id);
        debug_assert!(hotkeys::is_action(&a));
        a
    }
}
