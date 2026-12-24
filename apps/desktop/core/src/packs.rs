//! Weekly Voices: data-only preset packs from one trusted place.
//!
//! The index and the packs are JSON files in the project's own repository. A pack is accepted only
//! if its size and SHA-256 match the index and every preset in it passes the normal validator.
//! Nothing in a pack can be executed, and installing one never removes a voice.

use crate::{store, Res};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, time::Duration};
use voxform_dsp::{preset::ENGINE_LEVEL, Preset};

/// The only place packs are fetched from.
pub const SOURCE: &str = "https://raw.githubusercontent.com/V-Vendetta21/Voxform/main/releases/";
pub const MAX_INDEX: u64 = 512 * 1024;
pub const MAX_PACK: u64 = 2 * 1024 * 1024;
pub const MAX_PRESETS: usize = 64;
const SCHEMA: u32 = 1;

/// Seam for tests.
pub trait Fetch: Send + Sync {
    fn get(&self, url: &str, limit: u64) -> Res<Vec<u8>>;
}

pub struct Https;

impl Fetch for Https {
    fn get(&self, url: &str, limit: u64) -> Res<Vec<u8>> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(2)
            .timeout_global(Some(Duration::from_secs(20)))
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            // Identifies the program, never the user.
            .user_agent("Voxform")
            .build()
            .into();
        let mut r = agent.get(url).call().map_err(|e| match e {
            ureq::Error::StatusCode(404) => "No voice packs have been published yet.".to_string(),
            ureq::Error::StatusCode(c) => format!("The server answered with error {c}. Try again later."),
            _ => "Could not reach GitHub. Installed voices keep working offline.".to_string(),
        })?;
        r.body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|_| "The download was interrupted or larger than allowed.".to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preview {
    pub id: String,
    pub kind: voxform_dsp::Kind,
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub id: String,
    pub version: String,
    pub title: String,
    pub published: String,
    pub notes: String,
    /// Lowest engine level that can play everything in the pack.
    pub engine: u32,
    /// Path below [`SOURCE`].
    pub file: String,
    pub sha256: String,
    pub bytes: u64,
    pub presets: Vec<Preview>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppRelease {
    pub version: String,
    pub url: String,
    #[serde(default)]
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AppReleases {
    pub stable: Option<AppRelease>,
    pub preview: Option<AppRelease>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Index {
    pub schema: u32,
    #[serde(default)]
    pub app: AppReleases,
    pub packs: Vec<Listing>,
}

#[derive(Clone, Debug)]
pub struct Pack {
    pub id: String,
    pub version: String,
    pub title: String,
    pub official: bool,
    pub presets: Vec<Preset>,
}

#[derive(Deserialize)]
struct PackFile {
    schema: u32,
    id: String,
    version: String,
    title: String,
    presets: Vec<serde_json::Value>,
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 60 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn newer(a: &str, b: &str) -> bool {
    let v = |s: &str| s.trim_start_matches('v').split(['.', '-']).map(|p| p.parse::<u32>().unwrap_or(0)).take(3).collect::<Vec<_>>();
    v(a) > v(b)
}

pub fn parse_index(bytes: &[u8]) -> Res<Index> {
    let mut i: Index = serde_json::from_slice(bytes).map_err(|_| "The pack index is damaged.".to_string())?;
    if i.schema != SCHEMA {
        return Err("The pack index needs a newer version of Voxform.".into());
    }
    // One odd entry must not hide the others.
    i.packs.retain(|p| {
        plain(&p.id)
            && p.bytes > 0
            && p.bytes <= MAX_PACK
            && p.sha256.len() == 64
            && p.file.strip_prefix("packs/").and_then(|f| f.strip_suffix(".json")).is_some_and(plain)
    });
    let trusted = |r: &AppRelease| r.url.starts_with("https://github.com/V-Vendetta21/Voxform/releases/");
    i.app.stable = i.app.stable.filter(trusted);
    i.app.preview = i.app.preview.filter(trusted);
    Ok(i)
}

pub fn parse_pack(bytes: &[u8], official: bool) -> Res<Pack> {
    if bytes.len() as u64 > MAX_PACK {
        return Err("The pack is larger than 2 MB.".into());
    }
    let f: PackFile = serde_json::from_slice(bytes).map_err(|_| "This is not a Voxform pack.".to_string())?;
    if f.schema != SCHEMA {
        return Err("This pack needs a newer version of Voxform.".into());
    }
    if !plain(&f.id) || f.presets.is_empty() || f.presets.len() > MAX_PRESETS {
        return Err("This pack is not valid.".into());
    }
    let mut presets: Vec<Preset> = Vec::new();
    for v in &f.presets {
        let p = Preset::parse(&v.to_string()).map_err(|e| {
            let name = v.get("id").and_then(|i| i.as_str()).unwrap_or("a preset");
            format!("The pack was refused because {name} is not valid: {}", e.first().map(|i| i.to_string()).unwrap_or_default())
        })?;
        if p.id.starts_with("user.") || presets.iter().any(|x| x.id == p.id) {
            return Err(format!("The pack was refused because of the id \"{}\".", p.id));
        }
        presets.push(p);
    }
    Ok(Pack { id: f.id, version: f.version, title: f.title, official, presets })
}

pub fn fetch_index(net: &dyn Fetch) -> Res<Index> {
    parse_index(&net.get(&format!("{SOURCE}index.json"), MAX_INDEX)?)
}

pub fn hex(d: impl AsRef<[u8]>) -> String {
    d.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads, verifies and stores one pack.
pub fn install(net: &dyn Fetch, l: &Listing, dir: &Path) -> Res<Pack> {
    if l.engine > ENGINE_LEVEL {
        return Err("This pack needs a newer version of Voxform. Your current voices are not affected.".into());
    }
    let bytes = net.get(&format!("{SOURCE}{}", l.file), l.bytes)?;
    if bytes.len() as u64 != l.bytes || hex(Sha256::digest(&bytes)) != l.sha256.to_lowercase() {
        return Err("The download does not match its published checksum and was discarded.".into());
    }
    let pack = parse_pack(&bytes, true)?;
    if pack.id != l.id || pack.version != l.version {
        return Err("The pack does not match its listing and was discarded.".into());
    }
    keep(&bytes, &pack, dir)?;
    Ok(pack)
}

/// Official and imported packs live in different folders, so a pack cannot claim to be official.
fn keep(bytes: &[u8], p: &Pack, dir: &Path) -> Res {
    let text = std::str::from_utf8(bytes).map_err(|_| "This is not a Voxform pack.".to_string())?;
    store::write(&dir.join(if p.official { "official" } else { "community" }).join(format!("{}.json", p.id)), text)
}

pub fn import(bytes: &[u8], dir: &Path) -> Res<Pack> {
    let p = parse_pack(bytes, false)?;
    keep(bytes, &p, dir)?;
    Ok(p)
}

pub fn installed(dir: &Path) -> Vec<Pack> {
    let mut out = Vec::new();
    for (sub, official) in [("official", true), ("community", false)] {
        let mut files: Vec<_> = fs::read_dir(dir.join(sub)).into_iter().flatten().flatten().map(|e| e.path()).collect();
        files.sort();
        out.extend(files.iter().filter_map(|f| parse_pack(&fs::read(f).ok()?, official).ok()));
    }
    out
}
