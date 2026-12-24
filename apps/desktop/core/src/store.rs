//! JSON files that survive crashes and bad edits.

use serde::{de::DeserializeOwned, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// Writes to a temporary file and renames it, so a crash leaves either the old or the new version.
pub fn write(path: &Path, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not save {}: {e}", path.display());
    if let Some(d) = path.parent() {
        fs::create_dir_all(d).map_err(fail)?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp).map_err(fail)?;
    f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(fail)?;
    drop(f);
    fs::rename(&tmp, path).map_err(fail)
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    write(path, &serde_json::to_string_pretty(value).map_err(|e| e.to_string())?)
}

pub enum Loaded<T> {
    Missing,
    Ok(T),
    /// The file was unreadable and has been set aside under the returned name.
    Damaged(PathBuf),
}

/// `migrate` sees the raw document before it is given a type.
pub fn load<T: DeserializeOwned>(path: &Path, migrate: impl FnOnce(&mut serde_json::Value)) -> Loaded<T> {
    let Ok(text) = fs::read_to_string(path) else { return Loaded::Missing };
    let parsed = serde_json::from_str::<serde_json::Value>(&text).and_then(|mut v| {
        migrate(&mut v);
        serde_json::from_value(v)
    });
    match parsed {
        Ok(v) => Loaded::Ok(v),
        Err(_) => {
            // Never overwrite something that could still be repaired by hand.
            let aside = path.with_extension("damaged.json");
            let _ = fs::rename(path, &aside);
            Loaded::Damaged(aside)
        }
    }
}
