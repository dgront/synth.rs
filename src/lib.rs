//! Sound processing modules and shared audio types for the synthesizer.
pub mod modules;
pub mod settings;
pub mod sound;

use modules::Module;

mod sequencer;
pub use sequencer::{Sequencer, SequencerConfig, Step};

mod io_utils;
mod notes;
mod devices;
mod keyboard;
mod synthesizer;

pub use synthesizer::Synthesizer;
