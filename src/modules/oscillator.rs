use std::collections::HashMap;
use log::info;
use crate::Module;
use crate::modules::{calculate_frequency, Input, Parameter};
use crate::sound::SoundWave;

/// Generates a single audio waveform with optional pitch modulation.
pub struct Oscillator {
    /// Detune offset in semitones applied when the base frequency is set.
    frequency_ratio: f64,
    /// Base frequency in hertz, modified further by the stored detune offset.
    frequency: f64,
    /// Gate state; when false, the oscillator outputs zeros.
    gate: bool,
    phase: f64,
    waveform: SoundWave,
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
        // ---------- Don't generate sound if the gate is closed
        if self.gate == false {
            output.fill(0.0);
            return;
        }

        match inputs.get(&Input::Frequency) {
            Some(freq_input) if !freq_input.is_empty() => {
                self.waveform.sample_modulated(&mut self.phase, self.frequency, freq_input, output);
            }
            _ => {
                self.waveform.sample(&mut self.phase, self.frequency, output);
            }
        }
    }
}

impl Oscillator {
    /// Creates a 440 Hz sine oscillator with a closed gate and a stored one-semitone detune offset.
    pub fn new(name: impl Into<String>) -> Self {
        Self { phase: 0.0, frequency_ratio: 1.0, frequency: 440.0, name: name.into(), gate: false, waveform: SoundWave::Sine}
    }

    /// Sets the base frequency in hertz and applies the stored detune offset.
    pub fn set_frequency(&mut self, new_freq: f64) {
        self.frequency = calculate_frequency(new_freq, 1.0, self.frequency_ratio);
        info!("Oscillator {} frequency set to {} Hz", self.name, self.frequency);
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
    pub(super) fn from_attrs(frequency_ratio: f64, frequency: f64, gate: bool, waveform: SoundWave, name: String) -> Self {

        Self { frequency_ratio, frequency, gate, phase: 0.0, waveform, name }
    }
}
