use std::path::PathBuf;

use clap::Parser;
use synth::Synthesizer;

mod recording;

const DEFAULT_PATCH: &str = include_str!("../docs/retro_synth_bass.toml");

#[derive(Parser)]
struct Args {
    /// TOML patch file. Omit it to play the built-in patch.
    patch: Option<PathBuf>,

    /// Render to a WAV, FLAC, MP3, or audio-only MP4 file.
    #[arg(long, value_name = "FILENAME", requires = "duration")]
    record: Option<PathBuf>,

    /// Recording duration in seconds.
    #[arg(long, value_name = "SECONDS", requires = "record", value_parser = recording::sample_count)]
    duration: Option<u64>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args = Args::parse();
    if let (Some(path), Some(samples)) = (args.record, args.duration) {
        let patch = match args.patch {
            Some(patch) => std::fs::read_to_string(patch)?,
            None => DEFAULT_PATCH.to_owned(),
        };
        return recording::record(&patch, &path, samples);
    }
    let mut synth = match args.patch {
        Some(path) => Synthesizer::from_toml(&path)?,
        None => Synthesizer::from_toml_str(DEFAULT_PATCH)?,
    };
    println!("Synthesizer running. Press Ctrl+C to stop.");
    synth.run()
}
