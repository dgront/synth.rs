use std::collections::HashMap;

use crate::modules::{Input, Module, Parameter};
use crate::settings::SAMPLING_RATE;

// Jezar Wakefield's Freeverb delay lengths at 44.1 kHz.
const COMB_DELAYS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const DIFFUSER_DELAYS: [usize; 4] = [556, 441, 341, 225];
const INPUT_GAIN: f32 = 0.015;
const DIFFUSER_FEEDBACK: f32 = 0.5;
const DEFAULT_ROOM_SIZE: f32 = 0.5;
const DEFAULT_DAMPING: f32 = 0.5;
const DEFAULT_MIX: f32 = 0.3;

/// Mono Freeverb with parallel damped comb filters and cascaded diffusers.
pub struct Freeverb {
    name: String,
    room_size: f32,
    damping: f32,
    mix: f32,
    combs: [Comb; COMB_DELAYS.len()],
    diffusers: [DelayLine; DIFFUSER_DELAYS.len()],
}

impl Freeverb {
    /// Creates a reverb with a medium room size, medium damping, and 30% wet mix.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(name, DEFAULT_ROOM_SIZE.into(), DEFAULT_DAMPING.into(), DEFAULT_MIX.into())
    }

    /// Creates a reverb with normalized room size, damping, and wet mix in 0–1.
    pub fn from_attrs(name: impl Into<String>, room_size: f64, damping: f64, mix: f64) -> Self {
        Self {
            name: name.into(),
            room_size: normalized(room_size, DEFAULT_ROOM_SIZE),
            damping: normalized(damping, DEFAULT_DAMPING),
            mix: normalized(mix, DEFAULT_MIX),
            combs: COMB_DELAYS.map(|delay| Comb { delay: DelayLine::new(delay), low_pass: 0.0 }),
            diffusers: DIFFUSER_DELAYS.map(DelayLine::new),
        }
    }
}

impl Module for Freeverb {
    fn name(&self) -> &str {
        &self.name
    }

    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::RoomSize(size) => self.room_size = normalized(size, self.room_size),
            Parameter::Damping(damping) => self.damping = normalized(damping, self.damping),
            Parameter::Mix(mix) => self.mix = normalized(mix, self.mix),
            _ => {}
        }
    }

    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {

        let audio = inputs.get(&Input::AudioIn).expect("Freeverb requires AudioIn");
        assert_eq!(audio.len(), output.len());

        let feedback = 0.7 + 0.28 * self.room_size;
        let damping = 0.4 * self.damping;
        let dry_gain = 1.0 - self.mix;
        let wet_gain = 3.0 * self.mix;

        for (&input, output) in audio.iter().zip(output) {
            let excitation = input * INPUT_GAIN;
            let mut wet = self.combs.iter_mut()
                .map(|comb| comb.process(excitation, feedback, damping))
                .sum::<f32>();
            for diffuser in &mut self.diffusers {
                let delayed = diffuser.read();
                diffuser.write(wet + delayed * DIFFUSER_FEEDBACK);
                wet = delayed - wet;
            }
            *output = input * dry_gain + wet * wet_gain;
        }
    }
}

struct Comb {
    delay: DelayLine,
    low_pass: f32,
}

impl Comb {
    fn process(&mut self, input: f32, feedback: f32, damping: f32) -> f32 {
        let delayed = self.delay.read();
        self.low_pass = flush_subnormal(delayed * (1.0 - damping) + self.low_pass * damping);
        self.delay.write(input + feedback * self.low_pass);
        delayed
    }
}

struct DelayLine {
    samples: Vec<f32>,
    position: usize,
}

impl DelayLine {
    fn new(delay: usize) -> Self {
        let frames = (delay as f64 * SAMPLING_RATE / 44_100.0).round() as usize;
        Self { samples: vec![0.0; frames.max(1)], position: 0 }
    }

    fn read(&self) -> f32 {
        self.samples[self.position]
    }

    fn write(&mut self, sample: f32) {
        self.samples[self.position] = flush_subnormal(sample);
        self.position += 1;
        if self.position == self.samples.len() {
            self.position = 0;
        }
    }
}

fn normalized(value: f64, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) as f32 } else { fallback }
}

fn flush_subnormal(sample: f32) -> f32 {
    if sample.abs() < f32::MIN_POSITIVE { 0.0 } else { sample }
}
