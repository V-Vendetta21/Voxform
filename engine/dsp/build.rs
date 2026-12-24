use std::{env, fs, path::Path};

/// Collects `presets/**/*.json` into a sorted static array.
fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../presets");
    let mut files = Vec::new();
    for dir in ["core", "timeline", "soundspaces"] {
        let dir = root.join(dir);
        println!("cargo:rerun-if-changed={}", dir.display());
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "json") {
                println!("cargo:rerun-if-changed={}", p.display());
                files.push(p.canonicalize().unwrap());
            }
        }
    }
    files.sort();
    let mut out = String::from("static BUNDLED: &[&str] = &[\n");
    for f in &files {
        out += &format!("    include_str!({:?}),\n", f.display().to_string());
    }
    out += "];\n";
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("bundled.rs"), out).unwrap();
}
