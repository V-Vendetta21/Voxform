//! `voxform`: command-line companion to the desktop app.

mod offline;

use offline::Res;
use std::collections::BTreeMap;

pub struct Args {
    pub pos: Vec<String>,
    opts: BTreeMap<String, String>,
}

impl Args {
    fn parse(it: impl Iterator<Item = String>) -> Self {
        const FLAGS: [&str; 3] = ["schema", "json", "monitor"];
        let (mut pos, mut opts) = (Vec::new(), BTreeMap::new());
        let mut it = it.peekable();
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(k) if FLAGS.contains(&k) => {
                    opts.insert(k.into(), "1".into());
                }
                Some(k) => {
                    opts.insert(k.into(), it.next().unwrap_or_default());
                }
                None => pos.push(a),
            }
        }
        Self { pos, opts }
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.opts.get(k).map(|s| s.as_str())
    }
    pub fn num(&self, k: &str, d: f32) -> Res<f32> {
        Ok(self.get(k).map(|v| v.parse()).transpose().map_err(|_| format!("--{k} needs a number"))?.unwrap_or(d))
    }
    pub fn quality(&self) -> Res<voxform_dsp::Quality> {
        use voxform_dsp::Quality::*;
        Ok(match self.get("quality") {
            None | Some("balanced") => Balanced,
            Some("low") => Low,
            Some("high") => High,
            Some(o) => return Err(format!("unknown quality \"{o}\"").into()),
        })
    }
}

const HELP: &str = "\
voxform: tools for the Voxform voice engine

Presets
  list                               bundled voices, soundspaces and the Timeline
  lint FILE.json [...]               check presets before contributing them
  spec [--schema]                    stage and parameter tables, or the JSON Schema

Offline audio (WAV in, WAV out)
  render IN OUT [--voice ID|FILE] [--space ID|FILE] [--age N] [--intensity X] [--quality Q]
  render-all IN DIR                  every bundled preset
  calibrate SPEECH.wav PRESET.json   set gain_db so the preset matches the input loudness
  bench [--quality Q] [--json]       CPU share and latency of every stage and preset on this machine
";

#[cfg(feature = "live")]
const LIVE_HELP: &str = "
Live audio
  devices                            inputs, outputs and detected virtual routes
  route create|remove|verify         manage or test the virtual microphone
  run [--input D] [--route D] [--voice ID] [--space ID] [--age N] [--monitor] [--seconds N]
";

#[cfg(feature = "live")]
mod live;

fn main() {
    let mut argv = std::env::args().skip(1);
    let cmd = argv.next().unwrap_or_else(|| "help".into());
    let args = Args::parse(argv);
    let r = match cmd.as_str() {
        "list" => offline::cmd_list(),
        "lint" => offline::cmd_lint(&args),
        "spec" => offline::cmd_spec(&args),
        "render" => offline::cmd_render(&args),
        "render-all" => offline::cmd_render_all(&args),
        "calibrate" => offline::cmd_calibrate(&args),
        "bench" => offline::cmd_bench(&args),
        #[cfg(feature = "live")]
        "devices" => live::cmd_devices(),
        #[cfg(feature = "live")]
        "route" => live::cmd_route(&args),
        #[cfg(feature = "live")]
        "run" => live::cmd_run(&args),
        _ => {
            print!("{HELP}");
            #[cfg(feature = "live")]
            print!("{LIVE_HELP}");
            Ok(())
        }
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
