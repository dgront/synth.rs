use std::collections::HashMap;
use std::str::FromStr;

use crate::modules::{Input, Module, Parameter};
use crate::settings::DT;

/// Selects the stages and gate behavior of an envelope.
///
/// An envelope can be one-shot (AD), held (AR), or sustain a level until gate-off (ADSR).
/// Their behavior is summarized in the following table:
///
/// | Mode | Attack | Decay | Sustain | Release | Gate Behavior |
/// |------|--------|-------|---------|---------|----------------|
/// | AD   | Ramp to 1.0 | Ramp to 0.0 | None | None | Gate-off ignored |
/// | AR   | Ramp to 1.0 | None | None | Ramp to 0.0 | Gate-off starts release |
/// | ADSR | Ramp to 1.0 | Ramp to sustain level | Hold | Ramp to 0.0 | Gate-off starts release |
/// | ExtendedADSR | Ramp to 1.0 | Ramp to decay level | Ramp to sustain level | Ramp to 0.0 | Gate-off starts release |
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeMode {
    AD,
    AR,
    ADSR,
    ExtendedADSR,
}

impl FromStr for EnvelopeMode {
    type Err = &'static str;

    /// Parses an envelope mode name without regard to case.
    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name.to_ascii_lowercase().as_str() {
            "ad" => Ok(Self::AD),
            "ar" => Ok(Self::AR),
            "adsr" => Ok(Self::ADSR),
            "extended_adsr" => Ok(Self::ExtendedADSR),
            _ => Err("ad, ar, adsr, or extended_adsr"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
    Retrigger,
}

/// Generates an envelope for amplifier gain, filter cutoff, or another modulation input.
///
/// Stage durations are in seconds, and levels range from 0 to 1.
#[derive(Debug, Clone)]
pub struct Envelope {
    name: String,
    mode: EnvelopeMode,
    attack: f64,
    decay: f64,
    decay_level: f64,
    sustain_time: f64,
    sustain_level: f64,
    release: f64,
    gate: bool,
    stage: Stage,
    level: f64,
    target: f64,
    slope: f64,
    remaining: usize,
}

impl Envelope {
    /// Creates a one-shot envelope that attacks to full level and decays to zero even if the gate closes early.
    pub fn ad(name: impl Into<String>, attack: f64, decay: f64) -> Self {
        Self::new(name, EnvelopeMode::AD, attack, decay, 0.5, decay)
    }

    /// Creates an envelope that attacks to full level and holds it there until gate-off starts release.
    pub fn ar(name: impl Into<String>, attack: f64, release: f64) -> Self {
        Self::new(name, EnvelopeMode::AR, attack, release, 0.5, release)
    }

    /// Creates an envelope that decays from full level to a fixed sustain level and holds until gate-off.
    pub fn adsr(name: impl Into<String>, attack: f64, decay: f64, sustain_level: f64, release: f64) -> Self {
        Self::new(name, EnvelopeMode::ADSR, attack, decay, sustain_level, release)
    }

    /// Creates an envelope that starts in Attack and ramps from the decay level to the sustain level before release.
    pub fn extended_adsr(name: impl Into<String>, attack: f64, decay: f64, decay_level: f64, sustain_time: f64, sustain_level: f64, release: f64) -> Self {

        let mut envelope = Self::new(name, EnvelopeMode::ExtendedADSR, attack, decay, sustain_level, release);
        envelope.decay_level = decay_level.clamp(0.0, 1.0);
        envelope.sustain_time = sustain_time;
        envelope.enter(Stage::Attack);
        envelope
    }

    /// Creates an idle envelope with a closed gate and the given stage settings.
    fn new(name: impl Into<String>, mode: EnvelopeMode, attack: f64, decay: f64, sustain_level: f64, release: f64) -> Self {
        Self {
            name: name.into(),
            mode,
            attack,
            decay,
            decay_level: 0.0,
            sustain_time: 0.0,
            sustain_level: sustain_level.clamp(0.0, 1.0),
            release,
            gate: false,
            stage: Stage::Idle,
            level: 0.0,
            target: 0.0,
            slope: 0.0,
            remaining: 0,
        }
    }

    /// Returns the next stage after the current ramp finishes, skipping stages unused in this mode.
    fn next_stage(&self) -> Stage {
        match self.stage {
            Stage::Retrigger => Stage::Attack,
            Stage::Attack if self.mode == EnvelopeMode::AR => Stage::Sustain,
            Stage::Attack => Stage::Decay,
            Stage::Decay if self.mode == EnvelopeMode::AD => Stage::Idle,
            Stage::Decay => Stage::Sustain,
            Stage::Sustain => Stage::Release,
            Stage::Release | Stage::Idle => Stage::Idle,
        }
    }

    /// Enters a stage and computes its per-sample slope from the current level.
    ///
    /// Zero-duration ramps reach their target immediately. Idle and held sustain keep a constant level.
    fn enter(&mut self, mut stage: Stage) {
        loop {
            self.stage = stage;
            let (duration, target) = match stage {
                Stage::Idle => (0.0, 0.0),
                Stage::Attack => (self.attack, 1.0),
                Stage::Decay => {
                    let target = match self.mode {
                        EnvelopeMode::AD => 0.0,
                        EnvelopeMode::ExtendedADSR => self.decay_level,
                        _ => self.sustain_level,
                    };
                    (self.decay, target)
                }
                Stage::Sustain => match self.mode {
                    EnvelopeMode::AR => (0.0, 1.0),
                    EnvelopeMode::ExtendedADSR => (self.sustain_time, self.sustain_level),
                    _ => (0.0, self.sustain_level),
                },
                Stage::Release => (self.release, 0.0),
                Stage::Retrigger => (0.003, 0.0),
            };
            self.target = target;
            self.remaining = (duration / DT).ceil() as usize;
            if self.remaining > 0 {
                self.slope = (target - self.level) / self.remaining as f64;
                return;
            }

            self.level = target;
            if stage == Stage::Idle || (stage == Stage::Sustain && self.mode != EnvelopeMode::ExtendedADSR) {
                return;
            }
            stage = self.next_stage();
        }
    }

    /// Opens or closes the gate and enters the appropriate stage.
    ///
    /// Opening the gate starts Attack from idle or from the current level during AR Release.
    /// Other active stages ramp down over 3 ms before restarting Attack.
    /// Closing the gate starts Release during attack, decay, or sustain except in one-shot AD mode.
    fn set_gate(&mut self, open: bool) {
        self.gate = open;
        if open {
            let stage = match self.stage {
                Stage::Idle => Stage::Attack,
                Stage::Release if self.mode == EnvelopeMode::AR => Stage::Attack,
                _ => Stage::Retrigger,
            };
            self.enter(stage);
        } else if self.mode != EnvelopeMode::AD {
            match self.stage {
                Stage::Attack | Stage::Decay | Stage::Sustain => self.enter(Stage::Release),
                Stage::Retrigger if self.mode != EnvelopeMode::ExtendedADSR => self.enter(Stage::Release),
                _ => {}
            }
        }
    }

    /// Changes modes and restarts Attack from the current level if the gate is open, otherwise enters Idle.
    ///
    /// Switching between AD and AR carries the shared decay or release duration into the new mode.
    fn set_mode(&mut self, mode: EnvelopeMode) {
        if self.mode == mode { return; }
        // The QUAD uses one duration control for both of these modes.
        match (self.mode, mode) {
            (EnvelopeMode::AD, EnvelopeMode::AR) => self.release = self.decay,
            (EnvelopeMode::AR, EnvelopeMode::AD) => self.decay = self.release,
            _ => {}
        }
        self.mode = mode;
        self.enter(if self.gate { Stage::Attack } else { Stage::Idle });
    }
}

impl Module for Envelope {
    /// Returns the name of the envelope module.
    fn name(&self) -> &str { &self.name }

    /// Handles gate and mode changes or updates the envelope's shape.
    ///
    /// A shape change affecting the active stage recomputes it from the current level.
    fn set_parameter(&mut self, value: Parameter) {
        let affected_stage = match value {
            Parameter::Gate(open) => return self.set_gate(open),
            Parameter::EnvelopeMode(mode) => return self.set_mode(mode),
            Parameter::Attack(duration) if valid_duration(duration) => {
                self.attack = duration;
                Stage::Attack
            }
            Parameter::Decay(duration) if self.mode != EnvelopeMode::AR && valid_duration(duration) => {
                self.decay = duration;
                Stage::Decay
            }
            Parameter::Release(duration) if self.mode == EnvelopeMode::AD && valid_duration(duration) => {
                self.decay = duration;
                Stage::Decay
            }
            Parameter::Release(duration) if valid_duration(duration) => {
                self.release = duration;
                Stage::Release
            }
            Parameter::DecayLevel(level) if self.mode == EnvelopeMode::ExtendedADSR && level.is_finite() => {
                self.decay_level = level.clamp(0.0, 1.0);
                if self.stage == Stage::Sustain { Stage::Sustain } else { Stage::Decay }
            }
            Parameter::SustainTime(duration) if self.mode == EnvelopeMode::ExtendedADSR && valid_duration(duration) => {
                self.sustain_time = duration;
                Stage::Sustain
            }
            Parameter::SustainLevel(level) if level.is_finite()
                && matches!(self.mode, EnvelopeMode::ADSR | EnvelopeMode::ExtendedADSR) => {
                self.sustain_level = level.clamp(0.0, 1.0);
                if self.mode == EnvelopeMode::ADSR && self.stage == Stage::Decay {
                    Stage::Decay
                } else {
                    Stage::Sustain
                }
            }
            _ => return,
        };
        if self.stage == affected_stage {
            self.enter(affected_stage);
        }
    }

    /// Fills the output buffer with the next envelope samples.
    ///
    /// `level` is the current output value and `remaining` counts the samples left in the ramp.
    /// The final sample reaches the target before the envelope advances to the next stage.
    /// Idle and held sustain repeat the current level with no samples left to ramp.
    fn sample(&mut self, _inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        for sample in output {
            if self.remaining == 0 {
                *sample = self.level as f32;
            } else {
                self.remaining -= 1;
                if self.remaining == 0 {
                    self.level = self.target;
                    *sample = self.level as f32;
                    self.enter(self.next_stage());
                } else {
                    self.level += self.slope;
                    *sample = self.level as f32;
                }
            }
        }
    }
}

/// Returns whether a duration in seconds is finite and nonnegative.
fn valid_duration(duration: f64) -> bool {
    duration.is_finite() && duration >= 0.0
}
