mod devices;
mod io_utils;
mod keyboard;
mod synthesizer;
mod notes;
mod sequencer;

use std::path::PathBuf;

use clap::Parser;
use synth::modules::{Parameter, RtMessage};
use synth::{modules, settings, sound};

use crate::synthesizer::Synthesizer;

#[derive(Parser)]
struct Args {
    /// TOML patch file. Omit it to play the built-in patch.
    patch: Option<PathBuf>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args = Args::parse();
    let mut synth = match args.patch {
        Some(path) => Synthesizer::from_toml(&path)?,
        None => {
            let synth = Synthesizer::from_toml_str(include_str!("default_patch.toml"))?;
            synth.send_message(RtMessage::new("LFO1", Parameter::Depth(0.01)));
            synth.send_message(RtMessage::new("LFO1", Parameter::Frequency(10.0)));
            synth.send_message(RtMessage::new("Filter1", Parameter::Depth(2.5)));
            synth
        }
    };
    println!("Synthesizer running. Press Ctrl+C to stop.");
    synth.run()
}
