use std::collections::HashMap;
use log::info;
use crate::Module;
use crate::modules::{calculate_frequency, Input, Parameter};
use crate::sound::SoundWave;

/// Generates a single audio waveform with optional pitch modulation.
pub struct Oscillator {
    /// Detune offset in semitones applied when the base frequency is set.
    ///
    /// A value of -12 represents one octave down, 1 represents one semitone up, and 0.0833 represents one cent.
    frequency_ratio: f64,
    /// Base frequency in hertz, modified further by the stored detune offset.
    frequency: f64,
    /// Gate state; when false, the oscillator outputs zeros.
    gate: bool,
    phase: f64,
    waveform: SoundWave,
    bandlimited: bool,
    name: String,
}

impl Module for Oscillator {
    /// Sets the oscillator's base frequency, detune offset, gate state, or waveform.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Frequency(freq) => self.set_frequency(freq),
            Parameter::FrequencyRatio(ratio) => self.set_frequency_ratio(ratio),
            Parameter::Gate(state) => self.set_gate(state),
            Parameter::Waveform(waveform) => self.set_waveform(waveform),
            _ => {}
        }
    }

    /// Returns the name of the oscillator module.
    fn name(&self) -> &str { &self.name }
    
    /// Generates waveform samples with optional pitch modulation or outputs zeros when the gate is closed.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        self.sample_with_bandlimiting(inputs, output, self.bandlimited);
    }
}

impl Oscillator {
    pub(super) fn sample_with_bandlimiting(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32], bandlimited: bool) {
        // ---------- Don't generate sound if the gate is closed
        if self.gate == false {
            output.fill(0.0);
            return;
        }

        let modulation = inputs.get(&Input::Frequency).copied().filter(|input| !input.is_empty());
        self.waveform.render(&mut self.phase, self.frequency, modulation, output, bandlimited);
    }

    /// Creates a 440 Hz sine oscillator with a closed gate and a stored one-semitone detune offset.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(1.0, 440.0, false, SoundWave::Sine, name.into(), true)
    }

    /// Sets the base frequency in hertz and applies the stored detune offset.
    pub fn set_frequency(&mut self, new_freq: f64) {
        self.set_detuned_frequency(new_freq, self.frequency_ratio);
        info!("Oscillator {} frequency set to {} Hz", self.name, self.frequency);
    }

    pub(super) fn set_detuned_frequency(&mut self, base_frequency: f64, detune: f64) {
        self.frequency_ratio = detune;
        self.frequency = calculate_frequency(base_frequency, 1.0, detune);
    }

    /// Selects the waveform used to generate audio samples.
    pub fn set_waveform(&mut self, waveform: SoundWave) {
        self.waveform = waveform;
        info!("Oscillator {} waveform set to {:?}", self.name, waveform);
    }

    /// Sets the gate state and resets the waveform phase when opening it.
    pub fn set_gate(&mut self, state: bool) {
        self.gate = state;
        if self.gate {
            self.phase = 0.0; // Reset phase on gate open
        }
        info!("Oscillator {} gate set to {}", self.name, state);
    }

    /// Stores a detune offset in semitones and applies it to the current frequency.
    pub fn set_frequency_ratio(&mut self, new_ratio: f64) {

        self.frequency_ratio = new_ratio;
        self.frequency = calculate_frequency(self.frequency, 1.0, self.frequency_ratio);
        info!("Oscillator {} frequency_ratio set to {} and frequency to {} Hz",
            self.name, self.frequency_ratio, self.frequency);
    }

    /// Creates an oscillator with the given frequency, detune offset, gate state, and waveform.
    pub(super) fn from_attrs(frequency_ratio: f64, frequency: f64, gate: bool, waveform: SoundWave, name: String, bandlimited: bool) -> Self {

        Self { frequency_ratio, frequency, gate, phase: 0.0, waveform, name, bandlimited }
    }
}
