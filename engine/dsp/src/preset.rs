//! Declarative presets: parsing, validation, migration and resolution to engine values.
//!
//! A preset is data. It can only name stages and parameters that exist in [`crate::stages::STAGES`],
//! every number is range-checked, and there is no way to reference files, URLs or code.

use crate::stages::{self, Curve};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Current schema version. Older documents are migrated by [`migrate`].
pub const SCHEMA: u32 = 1;
/// Engine feature level that presets state in `engine`.
pub const ENGINE_LEVEL: u32 = 1;
pub const MAX_STAGES: usize = 12;
pub const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Voice,
    Soundspace,
    Timeline,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Number(f32),
    Name(String),
}

pub type Params = BTreeMap<String, ParamValue>;

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageDef {
    pub stage: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default)]
    pub params: Params,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub age: f32,
    pub label: String,
    /// Keys are `stage.param`, for example `voice.pitch`.
    pub params: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub schema: u32,
    pub kind: Kind,
    /// Stable, namespaced identifier such as `core.abyss`. Never reused for a different sound.
    pub id: String,
    pub version: String,
    pub name: String,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Lowest engine level that can play this preset.
    pub engine: u32,
    pub author: String,
    pub license: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub experimental: bool,
    /// Output trim so that switching voices does not change loudness.
    #[serde(default)]
    pub gain_db: f32,
    pub chain: Vec<StageDef>,
    /// Timeline presets only: parameter values at given positions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anchors: Vec<Anchor>,
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// JSON-pointer-like location.
    pub at: String,
    pub message: String,
}

impl std::fmt::Display for Issue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.at, self.message)
    }
}

/// One stage with every parameter filled in.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub stage: &'static str,
    pub values: Vec<f32>,
}

fn is_id(s: &str) -> bool {
    let ok = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    s.len() <= 80 && s.split('.').count() >= 2 && s.split('.').all(ok)
}

fn is_semver(s: &str) -> bool {
    let mut n = 0;
    s.split('.').all(|p| {
        n += 1;
        !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit())
    }) && n == 3
}

/// Upgrades older documents in place. Unknown newer versions are rejected by validation.
pub fn migrate(value: &mut serde_json::Value) {
    let Some(obj) = value.as_object_mut() else { return };
    // Editors use it for completion; it means nothing to the engine.
    obj.remove("$schema");
    let from = obj.get("schema").and_then(|v| v.as_u64());
    if from == Some(0) || (from.is_none() && obj.contains_key("modules")) {
        // Schema 0 (pre-release) used `modules`/`type` and had no licence or engine fields.
        if let Some(serde_json::Value::Array(mut mods)) = obj.remove("modules") {
            for m in &mut mods {
                if let Some(m) = m.as_object_mut() {
                    if let Some(t) = m.remove("type") {
                        m.insert("stage".into(), t);
                    }
                }
            }
            obj.insert("chain".into(), serde_json::Value::Array(mods));
        }
        obj.insert("schema".into(), 1.into());
        obj.entry("engine").or_insert(1.into());
        obj.entry("license").or_insert("CC0-1.0".into());
        obj.entry("author").or_insert("Unknown".into());
        obj.entry("version").or_insert("1.0.0".into());
        obj.entry("kind").or_insert("voice".into());
        obj.entry("category").or_insert("custom".into());
        obj.entry("description").or_insert("".into());
    }
}

impl Preset {
    /// Parses, migrates and fully validates a document.
    pub fn parse(json: &str) -> Result<Self, Vec<Issue>> {
        let fail = |at: &str, m: String| vec![Issue { at: at.into(), message: m }];
        if json.len() > MAX_BYTES {
            return Err(fail("/", format!("larger than {} KiB", MAX_BYTES / 1024)));
        }
        let mut value: serde_json::Value = serde_json::from_str(json).map_err(|e| fail("/", format!("not valid JSON: {e}")))?;
        migrate(&mut value);
        let preset: Preset = serde_json::from_value(value).map_err(|e| fail("/", e.to_string()))?;
        let issues = preset.validate();
        if issues.is_empty() {
            Ok(preset)
        } else {
            Err(issues)
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn validate(&self) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut bad = |at: String, message: String| out.push(Issue { at, message });
        if self.schema != SCHEMA {
            bad("/schema".into(), format!("unsupported schema {}, this build understands {SCHEMA}", self.schema));
        }
        if self.engine == 0 || self.engine > ENGINE_LEVEL {
            bad("/engine".into(), format!("needs engine level {}, this build provides {ENGINE_LEVEL}", self.engine));
        }
        if !is_id(&self.id) {
            bad("/id".into(), "use lowercase letters, digits and hyphens with a namespace, e.g. my-name.night-train".into());
        }
        if !is_semver(&self.version) {
            bad("/version".into(), "use MAJOR.MINOR.PATCH".into());
        }
        let len = |s: &str| s.chars().count();
        if len(self.name.trim()) == 0 || len(&self.name) > 32 {
            bad("/name".into(), "1 to 32 characters".into());
        }
        if len(&self.description) > 200 {
            bad("/description".into(), "at most 200 characters".into());
        }
        if self.author.trim().is_empty() || len(&self.author) > 80 {
            bad("/author".into(), "1 to 80 characters".into());
        }
        if self.license.trim().is_empty() || len(&self.license) > 40 {
            bad("/license".into(), "an SPDX identifier such as CC0-1.0".into());
        }
        if self.tags.len() > 8 || self.tags.iter().any(|t| t.is_empty() || len(t) > 24) {
            bad("/tags".into(), "at most 8 tags of 1 to 24 characters".into());
        }
        if !(self.gain_db.is_finite() && (-24.0..=12.0).contains(&self.gain_db)) {
            bad("/gain_db".into(), "must be between -24 and 12".into());
        }
        if self.chain.len() > MAX_STAGES {
            bad("/chain".into(), format!("at most {MAX_STAGES} stages"));
        }
        for (i, s) in self.chain.iter().enumerate() {
            let Some(spec) = stages::spec(&s.stage) else {
                bad(format!("/chain/{i}/stage"), format!("unknown stage \"{}\"", s.stage));
                continue;
            };
            for (k, v) in &s.params {
                let at = format!("/chain/{i}/params/{k}");
                let Some(idx) = spec.index(k) else {
                    bad(at, format!("stage \"{}\" has no parameter \"{k}\"", s.stage));
                    continue;
                };
                let ps = &spec.params[idx];
                match (v, ps.curve) {
                    (ParamValue::Name(n), Curve::Choice(o)) if o.contains(&n.as_str()) => {}
                    (_, Curve::Choice(o)) => bad(at, format!("must be one of {}", o.join(", "))),
                    (ParamValue::Number(n), _) if n.is_finite() && *n >= ps.min && *n <= ps.max => {}
                    (ParamValue::Number(n), _) => bad(at, format!("{n} is outside {} to {} {}", ps.min, ps.max, ps.unit).trim_end().into()),
                    (ParamValue::Name(_), _) => bad(at, "must be a number".into()),
                }
            }
        }
        let voices = self.chain.iter().filter(|s| s.stage == "voice").count();
        if voices > 1 {
            bad("/chain".into(), "only one voice stage is allowed; use its layers instead".into());
        }
        if self.chain.iter().filter(|s| s.stage == "reverb").count() > 2 {
            bad("/chain".into(), "at most two reverb stages".into());
        }
        if self.kind == Kind::Timeline {
            if self.anchors.len() < 2 || self.anchors.len() > 24 {
                bad("/anchors".into(), "2 to 24 anchors".into());
            }
            if self.anchors.windows(2).any(|w| w[1].age <= w[0].age) {
                bad("/anchors".into(), "ages must increase".into());
            }
            for (i, a) in self.anchors.iter().enumerate() {
                if !(5.0..=120.0).contains(&a.age) {
                    bad(format!("/anchors/{i}/age"), "must be between 5 and 120".into());
                }
                for (k, v) in &a.params {
                    let at = format!("/anchors/{i}/params/{k}");
                    match self.locate(k) {
                        None => bad(at, "must name a stage.param that is present in the chain".into()),
                        Some((si, pi)) => {
                            let ps = &stages::spec(&self.chain[si].stage).unwrap().params[pi];
                            if matches!(ps.curve, Curve::Choice(_)) {
                                bad(at, "choices cannot be interpolated".into());
                            } else if !(v.is_finite() && *v >= ps.min && *v <= ps.max) {
                                bad(at, format!("{v} is outside {} to {}", ps.min, ps.max));
                            }
                        }
                    }
                }
            }
        } else if !self.anchors.is_empty() {
            bad("/anchors".into(), "only timeline presets have anchors".into());
        }
        out
    }

    fn locate(&self, key: &str) -> Option<(usize, usize)> {
        let (stage, param) = key.split_once('.')?;
        let si = self.chain.iter().position(|s| s.stage == stage)?;
        Some((si, stages::spec(stage)?.index(param)?))
    }

    /// Fills in defaults and applies `intensity` (0 = neutral, 1 = as designed, up to 1.5).
    pub fn resolve(&self, intensity: f32) -> Vec<Resolved> {
        let k = if intensity.is_finite() { intensity.clamp(0.0, 1.5) } else { 1.0 };
        self.chain
            .iter()
            .filter(|s| s.enabled)
            .filter_map(|s| {
                let spec = stages::spec(&s.stage)?;
                let values = spec
                    .params
                    .iter()
                    .map(|ps| {
                        let v = match (s.params.get(ps.id), ps.curve) {
                            (Some(ParamValue::Number(n)), _) => *n,
                            (Some(ParamValue::Name(n)), Curve::Choice(o)) => o.iter().position(|x| x == n).unwrap_or(0) as f32,
                            _ => ps.default,
                        };
                        let v = match ps.neutral {
                            Some(n) if k != 1.0 => n + (v - n) * k,
                            _ => v,
                        };
                        if v.is_finite() {
                            v.clamp(ps.min, ps.max)
                        } else {
                            ps.default
                        }
                    })
                    .collect();
                Some(Resolved { stage: spec.id, values })
            })
            .collect()
    }

    /// Timeline position as a plain voice preset. Values between anchors follow a monotone cubic,
    /// so the curve passes through every anchor without overshooting it.
    pub fn at_age(&self, age: f32) -> Preset {
        let mut out = self.clone();
        out.kind = Kind::Voice;
        out.anchors.clear();
        let mut keys: Vec<&String> = self.anchors.iter().flat_map(|a| a.params.keys()).collect();
        keys.sort();
        keys.dedup();
        for key in keys {
            let Some((si, pi)) = self.locate(key) else { continue };
            let ps = &stages::spec(&self.chain[si].stage).unwrap().params[pi];
            let base = match self.chain[si].params.get(ps.id) {
                Some(ParamValue::Number(n)) => *n,
                _ => ps.neutral.unwrap_or(ps.default),
            };
            let pts: Vec<(f32, f32)> = self.anchors.iter().map(|a| (a.age, a.params.get(key).copied().unwrap_or(base))).collect();
            let v = monotone_cubic(&pts, age).clamp(ps.min, ps.max);
            out.chain[si].params.insert(ps.id.into(), ParamValue::Number(v));
        }
        out
    }
}

/// Fritsch–Carlson monotone interpolation, clamped at both ends.
fn monotone_cubic(p: &[(f32, f32)], x: f32) -> f32 {
    let n = p.len();
    if n == 0 {
        return 0.0;
    }
    if x <= p[0].0 || n == 1 {
        return p[0].1;
    }
    if x >= p[n - 1].0 {
        return p[n - 1].1;
    }
    let i = p.windows(2).position(|w| x < w[1].0).unwrap_or(n - 2);
    let slope = |i: usize| (p[i + 1].1 - p[i].1) / (p[i + 1].0 - p[i].0);
    let tangent = |i: usize| -> f32 {
        if i == 0 {
            slope(0)
        } else if i == n - 1 {
            slope(n - 2)
        } else {
            let (a, b) = (slope(i - 1), slope(i));
            if a * b <= 0.0 {
                0.0
            } else {
                2.0 * a * b / (a + b)
            }
        }
    };
    let h = p[i + 1].0 - p[i].0;
    let t = (x - p[i].0) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * p[i].1
        + (t3 - 2.0 * t2 + t) * h * tangent(i)
        + (-2.0 * t3 + 3.0 * t2) * p[i + 1].1
        + (t3 - t2) * h * tangent(i + 1)
}
