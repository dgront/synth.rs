use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::ops::RangeInclusive;
use std::str::FromStr;

use crate::modules::{Input, Module, Parameter};
use crate::settings::SAMPLING_RATE;

pub(super) const RATE_RANGE: RangeInclusive<f64> = 0.1..=SAMPLING_RATE;
pub(super) const DENSITY_RANGE: RangeInclusive<f64> = 0.0..=1.0;

/// Selects the spectral shape of a noise source.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum NoiseColor {
    #[default]
    White,
    Pink,
    Brown,
}

impl FromStr for NoiseColor {
    type Err = &'static str;

    /// Parses a noise color without regard to case.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name.to_ascii_lowercase().as_str() {
            "white" => Ok(Self::White),
            "pink" => Ok(Self::Pink),
            "brown" => Ok(Self::Brown),
            _ => Err("white, pink, or brown"),
        }
    }
}

/// Generates noise signal.
///
/// The struct holds each value until the next random update.
pub struct Noise {
    name: String,
    color: NoiseColor,
    rate: f64,
    density: f64,
    phase: f64,
    held: f32,
    rng: u32,
    pink: [f32; 3],
    brown: f32,
}

impl Noise {
    /// Creates white noise that updates every sample at full density.
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        let seed = RandomState::new().hash_one(&name) as u32;
        Self {
            name,
            color: NoiseColor::default(),
            rate: SAMPLING_RATE,
            density: 1.0,
            phase: SAMPLING_RATE,
            held: 0.0,
            rng: seed.max(1),
            pink: [0.0; 3],
            brown: 0.0,
        }
    }

    /// Creates noise with the selected color, update rate, and density.
    pub fn from_attrs(name: impl Into<String>, color: NoiseColor, rate: f64, density: f64) -> Self {
        let mut noise = Self::new(name);
        noise.color = color;
        noise.set_parameter(Parameter::Rate(rate));
        noise.set_parameter(Parameter::Density(density));
        noise
    }

    /// Advances the module's Xorshift32 generator and returns a uniform value in `[0, 1)`.
    #[inline]
    fn uniform(&mut self) -> f32 {
        let mut rng = self.rng;
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        self.rng = rng;
        (rng >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Shapes the next white sample, then applies the density mask.
    fn next_value(&mut self) -> f32 {
        if self.density == 0.0 { return 0.0; }
        let white = 2.0 * self.uniform() - 1.0;
        let value = match self.color {
            NoiseColor::White => white,
            NoiseColor::Pink => {
                // Mix three one-pole filters with spaced cutoffs and a little white noise.
                self.pink[0] += 0.0025 * (white - self.pink[0]);
                self.pink[1] += 0.025 * (white - self.pink[1]);
                self.pink[2] += 0.25 * (white - self.pink[2]);
                0.55 * self.pink[0] + 0.25 * self.pink[1] + 0.14 * self.pink[2] + 0.06 * white
            }
            NoiseColor::Brown => {
                // A leaky integrator rolls off highs without accumulating DC indefinitely.
                self.brown += 0.02 * (white - self.brown);
                3.0 * self.brown
            }
        };
        if self.density < 1.0 && f64::from(self.uniform()) >= self.density {
            0.0
        } else {
            value.clamp(-1.0, 1.0)
        }
    }
}

impl Module for Noise {
    fn name(&self) -> &str { &self.name }

    /// Updates the color, update rate in hertz, or probability of emitting noise.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::NoiseColor(color) => self.color = color,
            Parameter::Rate(rate) if RATE_RANGE.contains(&rate) => self.rate = rate,
            Parameter::Density(density) if DENSITY_RANGE.contains(&density) => {
                self.density = density;
                if density == 0.0 { self.held = 0.0; }
            }
            _ => {}
        }
    }

    /// Fills the output with noise held between updates according to the sample clock.
    fn sample(&mut self, _inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        for sample in output {
            if self.phase >= SAMPLING_RATE {
                self.phase -= SAMPLING_RATE;
                self.held = self.next_value();
            }
            *sample = self.held;
            self.phase += self.rate;
        }
    }
}
