use std::collections::HashMap;
use std::str::FromStr;

use crate::modules::{Input, Module, Parameter};

/// Selects how the driven signal is clipped.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DistortionMode {
    HardClip,
    #[default]
    SoftClip,
}

impl FromStr for DistortionMode {
    type Err = &'static str;

    /// Parses the mode name used in patches and control messages.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "hard_clip" => Ok(Self::HardClip),
            "soft_clip" => Ok(Self::SoftClip),
            _ => Err("hard_clip or soft_clip"),
        }
    }
}

/// Applies drive and clipping to a mono signal and blends it with the dry input.
pub struct Distortion {
    name: String,
    mode: DistortionMode,
    drive: f32,
    mix: f32,
}

impl Distortion {
    /// Creates a fully wet soft clipper with unity drive.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), mode: DistortionMode::default(), drive: 1.0, mix: 1.0 }
    }

    /// Creates a distortion with the selected mode, drive, and wet mix.
    pub fn from_attrs(name: impl Into<String>, mode: DistortionMode, drive: f64, mix: f64) -> Self {
        let mut distortion = Self::new(name);
        distortion.mode = mode;
        distortion.set_parameter(Parameter::Drive(drive));
        distortion.set_parameter(Parameter::Mix(mix));
        distortion
    }

    /// Blends the dry input with the signal processed by the selected clipping function.
    fn process<F: Fn(f32) -> f32>(&self, audio: &[f32], output: &mut [f32], clip: F) {
        let dry_gain = 1.0 - self.mix;
        for (&input, sample) in audio.iter().zip(output) {
            let wet = clip(input * self.drive);
            *sample = input * dry_gain + wet * self.mix;
        }
    }
}

impl Module for Distortion {
    fn name(&self) -> &str { &self.name }

    /// Updates the clipping mode, nonnegative drive, or normalized wet mix.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::DistortionMode(mode) => self.mode = mode,
            Parameter::Drive(drive) if drive.is_finite() => self.drive = drive.clamp(0.0, f32::MAX as f64) as f32,
            Parameter::Mix(mix) if mix.is_finite() => self.mix = mix.clamp(0.0, 1.0) as f32,
            _ => {}
        }
    }

    /// Clips a block of audio using the current mode.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        let audio = inputs.get(&Input::AudioIn).expect("Distortion requires AudioIn");
        assert_eq!(audio.len(), output.len());

        match self.mode {
            DistortionMode::HardClip => self.process(audio, output, |x| x.clamp(-1.0, 1.0)),
            DistortionMode::SoftClip => self.process(audio, output, |x| {
                let x = x.clamp(-3.0, 3.0);
                let x2 = x * x;
                // Rounding near saturation can put the approximation just outside the bounds.
                (x * (27.0 + x2) / (27.0 + 9.0 * x2)).clamp(-1.0, 1.0)
            }),
        }
    }
}
