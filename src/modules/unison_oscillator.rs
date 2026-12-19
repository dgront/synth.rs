use std::collections::{HashMap, TryReserveError};
use log::info;
use crate::Module;
use crate::modules::{Input, Oscillator, Parameter};
use crate::settings::BUFFER_FRAMES;
use crate::sound::SoundWave;

/// Holds a bank of oscillators with shared pitch, gate, and waveform controls.
pub struct UnisonOscillator {
    name: String,
    oscillators: Vec<Oscillator>,
    scratch: [f32; BUFFER_FRAMES],
    bandlimited: bool,
}

impl Module for UnisonOscillator {
    /// Updates the base frequency, gate state, or waveform of every voice.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Frequency(freq) => {
                info!("Base frequency for {} set to {} Hz", self.name, freq);
                for o in &mut self.oscillators {
                    o.set_frequency(freq);
                }
            },
            Parameter::Gate(state) => {
                self.set_gate(state);
            },
            Parameter::Waveform(waveform) => {
                for o in &mut self.oscillators {
                    o.set_waveform(waveform);
                }
            },
            _ => {}
        }
    }

    /// Returns the name of the unison oscillator module.
    fn name(&self) -> &str { &self.name }

    /// Renders and averages all voices for up to `BUFFER_FRAMES` samples.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {

        output.fill(0.0);
        if self.oscillators.is_empty() { return; }

        let scratch = &mut self.scratch[..output.len()];
        for oscillator in &mut self.oscillators {
            oscillator.sample_with_bandlimiting(inputs, scratch, self.bandlimited);
            for (mixed, &sample) in output.iter_mut().zip(scratch.iter()) {
                *mixed += sample;
            }
        }

        let voice_count = self.oscillators.len() as f32;
        for sample in output { *sample /= voice_count; }
    }
}

impl UnisonOscillator {
    /// Creates a five-voice unison oscillator with a detune spread of ±0.5 semitone.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(name, 5, 0.5)
    }

    /// Creates a bank of 440 Hz sine oscillators with closed gates and the given detune spread in semitones.
    pub fn from_attrs(name: impl Into<String>, n_voices: usize, detune_fraction: f64) -> Self {
        Self::try_from_attrs(name, n_voices, detune_fraction, true)
            .expect("could not allocate oscillator voices")
    }

    pub fn set_gate(&mut self, state: bool) {
        for o in &mut self.oscillators {
            o.set_gate(state);
        }
    }

    pub(super) fn try_from_attrs(name: impl Into<String>, n_voices: usize, detune_fraction: f64, bandlimited: bool) -> Result<Self, TryReserveError> {

        let mut oscillators = Vec::new();
        oscillators.try_reserve_exact(n_voices)?;
        let name_s: String = name.into();
        for i in 0..n_voices {
            let spread_factor = if n_voices > 1 {
                (i as f64 / (n_voices - 1) as f64) * 2.0 - 1.0
            } else {
                0.0
            };
            // Detune offset for this voice, scaled by the spread factor
            let voice_detune_offset = spread_factor * detune_fraction;
            let name = format!("{}-{}", &name_s, i);
            let voice = Oscillator::from_attrs(
                voice_detune_offset, 440.0, false, SoundWave::Sine, name, bandlimited,
            );
            oscillators.push(voice);
        }

        Ok(Self { name: name_s, oscillators, scratch: [0.0; BUFFER_FRAMES], bandlimited })
    }
}
