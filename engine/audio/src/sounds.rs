//! Loading soundboard files. Decoding happens on the caller's thread, never on the audio thread.

use crate::resample::Resampler;
use std::{fs::File, path::Path, sync::Arc};
use symphonia::core::{
    codecs::audio::AudioDecoderOptions,
    errors::Error as SymError,
    formats::{probe::Hint, FormatOptions, TrackType},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_SECONDS: f32 = 300.0;
pub const EXTENSIONS: &[&str] = &["wav", "aif", "aiff", "mp3", "flac", "ogg", "oga", "m4a", "mp4", "aac"];
const RATE: u32 = crate::ENGINE_RATE as u32;

#[derive(Clone)]
pub struct Clip {
    /// Mono at the engine rate.
    pub data: Arc<Vec<f32>>,
    pub seconds: f32,
    /// Peak level per slice, for drawing the trim view.
    pub overview: Vec<f32>,
    /// The file was longer than [`MAX_SECONDS`] and has been cut.
    pub truncated: bool,
}

pub fn load(path: &Path) -> Result<Clip, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot open the file: {e}"))?;
    if !meta.is_file() {
        return Err("This is not a file.".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("The file is {} MB. The limit is {} MB.", meta.len() / 1_048_576, MAX_FILE_BYTES / 1_048_576));
    }
    let file = File::open(path).map_err(|e| format!("Cannot open the file: {e}"))?;
    let mut hint = Hint::new();
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(e);
    }
    let unsupported = "This format is not supported. Use WAV, MP3, FLAC, OGG, AIFF or M4A.";
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|_| unsupported.to_string())?;
    let track = format.default_track(TrackType::Audio).ok_or("The file contains no audio.")?;
    let id = track.id;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or(unsupported)?.clone();
    let mut dec = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|_| unsupported.to_string())?;

    let (mut mono, mut scratch) = (Vec::<f32>::new(), Vec::<f32>::new());
    let (mut rate, mut truncated, mut broken) = (0u32, false, 0usize);
    // A damaged tail is common in the wild; an error just ends the loop and keeps what was read.
    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != id {
            continue;
        }
        match dec.decode(&packet) {
            Ok(buf) => {
                let r = buf.spec().rate();
                let ch = buf.spec().channels().count().max(1);
                if rate == 0 {
                    rate = r;
                }
                if r != rate {
                    return Err("The sample rate changes inside the file, which is not supported.".into());
                }
                scratch.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut scratch);
                mono.extend(scratch.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32));
            }
            Err(SymError::DecodeError(_)) => broken += 1,
            Err(_) => break,
        }
        if broken > 200 {
            return Err("The file is damaged.".into());
        }
        if rate > 0 && mono.len() as f32 / rate as f32 > MAX_SECONDS {
            mono.truncate((MAX_SECONDS * rate as f32) as usize);
            truncated = true;
            break;
        }
    }
    if !(4000..=384_000).contains(&rate) || mono.is_empty() {
        return Err("No audio could be read from this file.".into());
    }
    mono.iter_mut().for_each(|x| *x = if x.is_finite() { x.clamp(-1.5, 1.5) } else { 0.0 });
    let data = Resampler::convert(&mono, rate, RATE);
    let slice = data.len().div_ceil(240).max(1);
    let overview = data.chunks(slice).map(|c| c.iter().fold(0.0f32, |a, x| a.max(x.abs()))).collect();
    Ok(Clip { seconds: data.len() as f32 / RATE as f32, overview, data: Arc::new(data), truncated })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn wav(rate: u32, ch: u16, n: usize) -> Vec<u8> {
        let mut b = Vec::new();
        let bytes = (n * ch as usize * 2) as u32;
        b.extend(b"RIFF");
        b.extend((36 + bytes).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(ch.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * ch as u32 * 2).to_le_bytes());
        b.extend((ch * 2).to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(bytes.to_le_bytes());
        for i in 0..n {
            let v = ((i as f32 * 0.05).sin() * 16000.0) as i16;
            for _ in 0..ch {
                b.extend(v.to_le_bytes());
            }
        }
        b
    }
    fn tmp(name: &str, data: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("voxform-test-{}-{name}", std::process::id()));
        File::create(&p).unwrap().write_all(data).unwrap();
        p
    }

    #[test]
    fn loads_and_converts() {
        let p = tmp("ok.wav", &wav(22_050, 2, 22_050));
        let c = load(&p).unwrap();
        assert!((c.seconds - 1.0).abs() < 0.01, "{}", c.seconds);
        assert!(c.overview.len() <= 240 && c.overview.iter().any(|p| *p > 0.4));
        std::fs::remove_file(p).unwrap();
    }

    #[test]
    fn refuses_garbage_politely() {
        let junk: Vec<u8> = (0..5000u32).map(|i| ((i * 7919) >> 3) as u8).collect();
        for (name, data) in [("junk.mp3", junk), ("empty.wav", vec![]), ("cut.wav", wav(48_000, 1, 10)[..30].to_vec())] {
            let p = tmp(name, &data);
            assert!(load(&p).is_err(), "{name}");
            std::fs::remove_file(p).unwrap();
        }
        assert!(load(Path::new("/does/not/exist.wav")).is_err());
        assert!(load(&std::env::temp_dir()).is_err());
    }
}
