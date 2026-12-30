//! Sound processing modules and shared audio types for the synthesizer.
pub mod modules;
pub mod playback_state;
pub mod settings;
pub mod sound;

use modules::Module;

pub use modules::sequencer::{Sequencer, Step};

mod io_utils;
mod notes;
mod devices;
mod keyboard;
mod synthesizer;

pub use synthesizer::Synthesizer;
