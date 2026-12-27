use std::collections::HashMap;
use std::io;

use crate::io_utils::invalid_data;
use crate::modules::{calculate_frequency, Input, Module, Parameter};
use crate::settings::BUFFER_FRAMES;
use crate::sound::{voltage_to_frequency, SoundWave};

struct Voice {
    phase: f64,
    ratio: f64,
}

/// Mixes a fixed bank of independently phased oscillators tuned in semitones.
pub struct OscillatorBank {
    name: String,
    frequency: f64,
    tuning: f64,
    waveform: SoundWave,
    gate: bool,
    bandlimited: bool,
    voices: Vec<Voice>,
    gains: HashMap<usize, f32>,
    scratch: [f32; BUFFER_FRAMES],
    pitch_ratios: [f32; BUFFER_FRAMES],
}

impl OscillatorBank {
    pub(super) fn from_attrs(name: String, frequency: f64, intervals: &[f64], mut gains: HashMap<usize, f32>, bandlimited: bool) -> io::Result<Self> {

        if intervals.is_empty() { return Err(invalid_data("oscillator bank requires at least one interval")); }
        let voices = intervals.iter().map(|&interval| {
            let ratio = pitch_ratio(interval).ok_or_else(|| invalid_data("interval must have a finite positive pitch ratio"))?;
            Ok(Voice { phase: 0.0, ratio })
        }).collect::<io::Result<Vec<_>>>()?;

        if gains.is_empty() {
            gains.extend((1..=voices.len()).map(|channel| (channel, 1.0)));
        } else if gains.len() != voices.len()
            || gains.iter().any(|(&channel, gain)| !(1..=voices.len()).contains(&channel) || !gain.is_finite())
        {
            return Err(invalid_data("gains must provide a finite gain for each oscillator channel"));
        }

        Ok(Self {
            name, frequency, tuning: 1.0, waveform: SoundWave::Sine, gate: false, bandlimited, voices, gains,
            scratch: [0.0; BUFFER_FRAMES], pitch_ratios: [0.0; BUFFER_FRAMES],
        })
    }

    fn mix_block(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32], offset: usize) {

        let range = offset..offset + output.len();
        let ratios = inputs.get(&Input::Frequency).filter(|input| !input.is_empty()).map(|input| {
            let ratios = &mut self.pitch_ratios[..output.len()];
            for (ratio, &sample) in ratios.iter_mut().zip(&input[range.clone()]) {
                *ratio = voltage_to_frequency(1.0, sample) as f32;
            }
            &*ratios
        });
        let base = self.frequency * self.tuning;
        let scratch = &mut self.scratch[..output.len()];
        output.fill(0.0);
        for (index, voice) in self.voices.iter_mut().enumerate() {
            let frequency = base * voice.ratio;
            if !frequency.is_finite() { continue; }
            self.waveform.render_with_ratios(&mut voice.phase, frequency, ratios, scratch, self.bandlimited);

            let channel = index + 1;
            let gain = self.gains[&channel];
            if let Some(modulation) = inputs.get(&Input::ChannelGain(channel)).filter(|input| !input.is_empty()) {
                for ((mixed, &sample), &multiplier) in output.iter_mut().zip(scratch.iter()).zip(&modulation[range.clone()]) {
                    *mixed += sample * gain * multiplier;
                }
            } else {
                for (mixed, &sample) in output.iter_mut().zip(scratch.iter()) {
                    *mixed += sample * gain;
                }
            }
        }
        let scale = 1.0 / self.voices.len() as f32;
        for sample in output { *sample *= scale; }
    }
}

impl Module for OscillatorBank {
    fn name(&self) -> &str { &self.name }

    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Frequency(frequency) if frequency.is_finite() => self.frequency = frequency,
            Parameter::FrequencyRatio(semitones) => {
                if let Some(ratio) = pitch_ratio(semitones) { self.tuning = ratio; }
            }
            Parameter::Waveform(waveform) => self.waveform = waveform,
            Parameter::Gate(open) => {
                self.gate = open;
                if open {
                    for voice in &mut self.voices { voice.phase = 0.0; }
                }
            }
            Parameter::ChannelGain(channel, gain) if (gain as f32).is_finite() => {
                if let Some(current) = self.gains.get_mut(&channel) { *current = gain as f32; }
            }
            Parameter::Interval(channel, semitones) => {
                if let (Some(voice), Some(ratio)) = (
                    channel.checked_sub(1).and_then(|index| self.voices.get_mut(index)),
                    pitch_ratio(semitones),
                ) {
                    voice.ratio = ratio;
                }
            }
            _ => {}
        }
    }

    /// Renders the weighted bank, with a fixed divisor equal to the number of voices.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        if !self.gate {
            output.fill(0.0);
            return;
        }
        for (index, block) in output.chunks_mut(BUFFER_FRAMES).enumerate() {
            self.mix_block(inputs, block, index * BUFFER_FRAMES);
        }
    }
}

fn pitch_ratio(semitones: f64) -> Option<f64> {
    let ratio = calculate_frequency(1.0, 1.0, semitones);
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}
