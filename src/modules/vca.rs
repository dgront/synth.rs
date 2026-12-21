
use std::collections::HashMap;
use log::info;
use crate::Module;
use crate::modules::{Input, Parameter};

/// Scales audio by a base gain and an optional per-sample gain signal such as LFO.
pub struct VCA {
    /// Gain multiplier: 0.0 = silence, 1.0 = unity gain.
    ///
    /// Values above 1.0 amplify the input signal.
    gain: f64,
    name: String,
}

impl Module for VCA {
    /// Sets the base gain from a gain message.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Gain(gain) => self.set_gain(gain),
            _ => {}
        }
    }

    /// Returns the name of the amplifier module.
    fn name(&self) -> &str { &self.name }

    /// Scales the audio input by the base gain and any connected gain signal.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {

        let audio = inputs.get(&Input::AudioIn).expect("VCA requires AudioIn buffer");

        assert_eq!(audio.len(), output.len());

        match inputs.get(&Input::Gain) {
            Some(gain_input) if !gain_input.is_empty() => {
                self.apply_modulated(audio, gain_input, output);
            }
            _ => {
                self.apply(audio, output);
            }
        }
    }
}

impl VCA {
    /// Creates an amplifier with unity gain.
    pub fn new(name: impl Into<String>) -> Self {
        Self { gain: 1.0, name: name.into() }
    }

    /// Sets the base gain, clamping negative values to zero.
    pub fn set_gain(&mut self, gain: f64) {
        self.gain = gain.max(0.0);
        info!("VCA {} gain set to {}", self.name, self.gain);
    }

    /// Writes the input audio scaled by the base gain to the output buffer.
    pub fn apply(&self, audio: &[f32], output: &mut [f32]) {
        for (sample, &input) in output.iter_mut().zip(audio) {
            *sample = input * self.gain as f32;
        }
    }

    /// Scales each input sample by both the base gain and the corresponding modulation sample.
    pub fn apply_modulated(&self, audio: &[f32], modulation: &[f32], output: &mut [f32]) {

        assert_eq!(modulation.len(), output.len());

        for ((sample, &input), &gain) in output.iter_mut().zip(audio).zip(modulation) {
            *sample = input * self.gain as f32 * gain;
        }
    }

    /// Creates an amplifier with the given base gain, clamping negative values to zero.
    pub(super) fn from_attrs(gain: f64, name: String) -> Self {
        Self { gain: gain.max(0.0), name }
    }
}
