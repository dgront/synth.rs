#[doc(hidden)]
mod module;
pub use module::*;

#[doc(hidden)]
mod parameter;
pub use parameter::{Parameter, ParameterParseError};

mod module_config;
pub use module_config::{load_modules, ModuleConfig, modules_from_toml_table};

#[doc(hidden)]
mod lfo;
pub use lfo::*;

#[doc(hidden)]
mod noise;
pub use noise::{Noise, NoiseColor};

#[doc(hidden)]
mod oscillator;
pub use oscillator::*;

#[doc(hidden)]
mod oscillator_bank;
pub use oscillator_bank::OscillatorBank;

#[doc(hidden)]
mod envelope;
pub use envelope::*;

#[doc(hidden)]
mod filters;
pub use filters::*;

#[doc(hidden)]
mod unison_oscillator;
pub use unison_oscillator::*;

#[doc(hidden)]
mod chorus;
pub use chorus::*;

#[doc(hidden)]
mod distortion;
pub use distortion::{Distortion, DistortionMode};

#[doc(hidden)]
mod freeverb;
pub use freeverb::Freeverb;

#[doc(hidden)]
mod mixer;
pub use mixer::Mixer;

#[doc(hidden)]
mod vca;
pub mod sequencer;

pub use vca::*;

/// Calculates the frequency of a note given a base frequency, an octave ratio, and a detune fraction in semitones.
pub fn calculate_frequency(f_base: f64, octave_ratio: f64, detune_fraction: f64) -> f64 {

    // Detuning is specified in fractions of a semitone, where 12 semitones make an octave.
    let detune_factor = 2.0f64.powf(detune_fraction / 12.0);

    f_base * octave_ratio * detune_factor
}


