use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

use synth::settings::{BUFFER_FRAMES, SAMPLING_RATE};
use synth::Synthesizer;

/// Converts seconds to the nearest whole sample.
pub fn sample_count(seconds: &str) -> Result<u64, &'static str> {
    let seconds = seconds.parse::<f64>().map_err(|_| "duration must be a positive finite number")?;
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err("duration must be a positive finite number");
    }

    let samples = (seconds * SAMPLING_RATE).round();
    if samples < 1.0 || samples >= u64::MAX as f64 {
        return Err("duration is outside the supported sample count");
    }
    Ok(samples as u64)
}

/// Renders a patch and streams its mono blocks to FFmpeg.
pub fn record(patch: &str, path: &Path, samples: u64) -> Result<(), Box<dyn std::error::Error>> {
    let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or_default();
    let encoding: &[&str] = match extension.to_ascii_lowercase().as_str() {
        "wav" => &["-c:a", "pcm_f32le", "-f", "wav"],
        "flac" => &["-c:a", "flac", "-sample_fmt", "s32", "-f", "flac"],
        "mp3" => &["-c:a", "libmp3lame", "-f", "mp3"],
        "mp4" => &["-c:a", "aac", "-b:a", "192k", "-f", "mp4"],
        _ => return Err(format!("Unsupported recording extension for {} (use WAV, FLAC, MP3, or MP4)", path.display()).into()),
    };
    if path.try_exists()? {
        return Err(format!("Recording output already exists: {}", path.display()).into());
    }

    let start = Instant::now();
    let mut synth = Synthesizer::from_toml_str_offline(patch)?;
    let rate = (SAMPLING_RATE as u32).to_string();
    let mut ffmpeg = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-n"])
        .args(["-f", "f32le", "-ar", &rate, "-ac", "1", "-i", "pipe:0", "-vn"])
        .args(encoding)
        .arg(Path::new(".").join(path))
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|error| io::Error::new(error.kind(), format!("Could not start FFmpeg: {error}")))?;

    let mut stdin = ffmpeg.stdin.take().expect("FFmpeg stdin was piped");
    let written = write_pcm(&mut synth, samples, &mut stdin);
    drop(stdin);
    let status = ffmpeg.wait().map_err(|error| format!("Could not wait for FFmpeg: {error}"))?;
    if !status.success() {
        let detail = written.err().map(|error| format!(" while writing audio: {error}")).unwrap_or_default();
        return Err(format!("FFmpeg failed for {} ({status}){detail}", path.display()).into());
    }
    written.map_err(|error| io::Error::new(error.kind(), format!("Could not write audio to FFmpeg: {error}")))?;

    let elapsed = start.elapsed().as_secs_f64();
    let duration = samples as f64 / SAMPLING_RATE;
    println!("Recorded {} ({duration:.6} s of audio in {elapsed:.3} s, {:.1}x real time).", path.display(), duration / elapsed);
    Ok(())
}

fn write_pcm(synth: &mut Synthesizer, mut samples: u64, output: &mut impl Write) -> io::Result<()> {
    let mut bytes = [0; BUFFER_FRAMES * 4];
    while samples > 0 {
        let frames = samples.min(BUFFER_FRAMES as u64) as usize;
        let pcm = &mut bytes[..frames * 4];
        for (sample, bytes) in synth.render_block(frames).iter().zip(pcm.chunks_exact_mut(4)) {
            bytes.copy_from_slice(&sample.to_le_bytes());
        }
        output.write_all(pcm)?;
        samples -= frames as u64;
    }
    Ok(())
}
