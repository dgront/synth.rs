use std::collections::HashMap;
use log::info;
use crate::modules::{Input, Module, Parameter};
use crate::sound::SoundWave;

/// Generates a low-frequency waveform for modulating controls such as oscillator pitch or filter cutoff.
pub struct LFO {
    phase: f64,
    frequency: f64,
    depth: f64,
    gate: bool,
    waveform: SoundWave,
    name: String,
}

impl LFO {
    /// Creates a 1 Hz sine LFO with zero depth and a closed gate.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(name, 1.0, 0.0, false, SoundWave::Sine)
    }

    /// Creates an LFO with the given frequency in hertz, depth, gate state, and waveform.
    pub fn from_attrs(name: impl Into<String>, frequency: f64, depth: f64, gate: bool, waveform: SoundWave) -> Self {
        Self { phase: 0.0, frequency, depth, gate, waveform, name: name.into()}
    }
}

impl Module for LFO {

    /// Sets the modulation frequency in hertz, depth, or gate state.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Frequency(freq) => {
                self.frequency = freq;
                info!("LFO {} frequency set to {} Hz", self.name, self.frequency);
            },
            Parameter::Gate(state) => {
                self.gate = state;
                if self.gate {
                    self.phase = 0.0; // Reset phase on gate open
                }
                info!("LFO {} gate set to {}", self.name, state);
            },
            Parameter::Waveform(waveform) => {
                info!("LFO {} waveform set to {:?}", self.name, waveform);
                self.waveform = waveform;
            },
            Parameter::Depth(depth) => {
                self.depth = depth;
                info!("LFO {} depth set to {}", self.name, self.depth);
            },
            _ => {}
        }
    }

    /// Returns the name of the LFO module.
    fn name(&self) -> &str { &self.name }

    /// Fills the output with the waveform scaled by depth or with zeros when the gate is closed.
    fn sample(&mut self, _inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        // ---------- Don't generate sound if the gate is closed
        if self.gate == false {
            output.fill(0.0);
            return;
        }
        // ---------- Generate the LFO waveform
        self.waveform.sample(&mut self.phase, self.frequency, output);
        // ---------- Apply depth to the output
        for sample in output.iter_mut() {
            *sample *= self.depth as f32;
        }
    }
}
