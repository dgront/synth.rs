use std::collections::{HashMap, TryReserveError};
use log::{info, warn};
use crate::Module;
use crate::modules::{Input, Oscillator, Parameter};
use crate::settings::{BUFFER_FRAMES, DEFAULT_FREQUENCY};
use crate::sound::SoundWave;

/// Holds a bank of oscillators with shared pitch, gate, and waveform controls.
pub struct UnisonOscillator {
    name: String,
    oscillators: Vec<Oscillator>,
    scratch: [f32; BUFFER_FRAMES],
    bandlimited: bool,
    base_frequency: f64,
    detune: f64,
    waveform: SoundWave,
    gate: bool,
}

impl Module for UnisonOscillator {
    /// Updates the voices' shared settings, detune spread, or number.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Frequency(freq) => {
                self.base_frequency = freq;
                info!("Base frequency for {} set to {} Hz", self.name, freq);
                for o in &mut self.oscillators {
                    o.set_frequency(freq);
                }
            },
            Parameter::Gate(state) => {
                self.set_gate(state);
            },
            Parameter::Waveform(waveform) => {
                self.waveform = waveform;
                for o in &mut self.oscillators {
                    o.set_waveform(waveform);
                }
            },
            Parameter::Detune(detune) if detune.is_finite() => {
                self.retune_voices(detune);
            }
            Parameter::Voices(count) if count > 0 => {
                if let Err(error) = self.set_voice_count(count) {
                    warn!("Could not set {} to {count} voices: {error}", self.name);
                }
            }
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

    /// Creates a closed-gate sine bank with a 440 Hz base pitch and a detune spread in semitones.
    pub fn from_attrs(name: impl Into<String>, n_voices: usize, detune_fraction: f64) -> Self {
        Self::try_from_attrs(name, n_voices, DEFAULT_FREQUENCY, detune_fraction, SoundWave::Sine, true)
            .expect("could not allocate oscillator voices")
    }

    /// Sets the gate state for all voices.
    pub fn set_gate(&mut self, state: bool) {
        self.gate = state;
        for o in &mut self.oscillators {
            o.set_gate(state);
        }
    }

    /// Sets the detune spread in semitones for all voices, keeping the base frequency constant.
    pub fn retune_voices(&mut self, detune: f64) {

        self.detune = detune;
        let last = self.oscillators.len().saturating_sub(1);
        for (index, voice) in self.oscillators.iter_mut().enumerate() {
            let spread = if last > 0 {
                (index as f64 / last as f64) * 2.0 - 1.0
            } else {
                0.0
            };
            voice.set_detuned_frequency(self.base_frequency, spread * self.detune);
        }
    }

    /// Sets the number of voices in the unison oscillator, adding or removing oscillators as needed.
    ///
    /// All the voices will be detuned according to the current detune spread. Returns an error if memory allocation fails.
    pub fn set_voice_count(&mut self, count: usize) -> Result<(), TryReserveError> {
        let current = self.oscillators.len();
        if count == current {
            return Ok(());
        }
        self.oscillators.try_reserve_exact(count.saturating_sub(current))?;
        self.oscillators.truncate(count);
        for index in current..count {
            let name = format!("{}-{index}", self.name);
            let voice =
                Oscillator::from_attrs(0.0, self.base_frequency, self.gate, self.waveform, name, self.bandlimited);
            self.oscillators.push(voice);
        }
        self.retune_voices(self.detune);
        Ok(())
    }

    pub(super) fn try_from_attrs(
        name: impl Into<String>, n_voices: usize, base_frequency: f64, detune_fraction: f64,
        waveform: SoundWave, bandlimited: bool,
    ) -> Result<Self, TryReserveError> {

        let mut unison = Self {
            name: name.into(),
            oscillators: Vec::new(),
            scratch: [0.0; BUFFER_FRAMES],
            bandlimited,
            base_frequency,
            detune: detune_fraction,
            waveform,
            gate: false,
        };
        unison.set_voice_count(n_voices)?;
        Ok(unison)
    }
}
