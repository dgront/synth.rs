use std::collections::HashMap;
use std::fmt;
use log::debug;
use crate::modules::{Input, Module, Parameter};
use crate::settings::{DT};

/// Represents a stage of an ADSR envelope.
///
/// Timed stages store a level change per sample (`slope`) and a `duration` in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EnvelopeState {
    /// Ramps the level from zero toward one.
    Attack { slope: f64, duration: f64 },
    /// Ramps from the attack peak toward the decay level.
    Decay { slope: f64, duration: f64 },
    /// Ramps from the decay level toward the sustain level over a fixed duration.
    Sustain { slope: f64, duration: f64 },
    /// Ramps the level toward zero before entering the idle stage.
    Release { slope: f64, duration: f64 },
    /// Holds the output at zero until the envelope starts again.
    Iddle,
    /// Ramps the current level toward zero before restarting the attack.
    Retrigger { slope: f64, duration: f64 },
}

impl fmt::Display for EnvelopeState {
    /// Writes the stage name and its slope and duration when available.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Attack { slope, duration } => {
                write!(f, "Attack(slope={slope}, duration={duration})")
            }
            Self::Decay { slope, duration } => {
                write!(f, "Decay(slope={slope}, duration={duration})")
            }
            Self::Sustain { slope, duration } => {
                write!(f, "Sustain(slope={slope}, duration={duration})")
            }
            Self::Release { slope, duration } => {
                write!(f, "Release(slope={slope}, duration={duration})")
            }
            Self::Iddle => write!(f, "Idle"),
            Self::Retrigger { slope, duration } => {
                write!(f, "Retrigger(slope={slope}, duration={duration})")
            }
        }
    }
}

impl EnvelopeState {
    fn with_ramp(self, slope: f64, duration: f64) -> Self {
        match self {
            Self::Attack { .. } => Self::Attack { slope, duration },
            Self::Decay { .. } => Self::Decay { slope, duration },
            Self::Sustain { .. } => Self::Sustain { slope, duration },
            Self::Release { .. } => Self::Release { slope, duration },
            _ => unreachable!(),
        }
    }

    fn slope(&self) -> f64 {
        match self {
            EnvelopeState::Attack { slope,.. } => { *slope }
            EnvelopeState::Decay { slope,.. } => { *slope }
            EnvelopeState::Sustain { slope,.. } => { *slope }
            EnvelopeState::Release { slope,.. } => { *slope }
            EnvelopeState::Iddle  => { 0.0 }
            EnvelopeState::Retrigger { slope,.. } => { *slope }
        }
    }
    fn duration(&self) -> f64 {
        match self {
            EnvelopeState::Attack { duration, .. } => { *duration }
            EnvelopeState::Decay { duration,.. } => { *duration }
            EnvelopeState::Sustain { duration,.. } => { *duration }
            EnvelopeState::Release { duration,.. } => { *duration }
            EnvelopeState::Iddle  => { 100000.0 }
            EnvelopeState::Retrigger { duration,.. } => { *duration }
        }
    }
}

/// Generates an attack, decay, sustain, and release (ADSR) modulation signal.
///
/// The envelope starts in attack and applies a linear ramp sample by sample in each
/// timed stage. Sustain runs for its configured duration before release, and a gate-off
/// message during attack, decay, or sustain starts release early. A gate-on message
/// during an active stage ramps the level toward zero over 3 ms before restarting attack.
/// Route the output to controls such as amplifier gain or filter cutoff.
#[derive(Debug, Clone)]
pub struct ExtendedADSREnvelope {
    stages: [EnvelopeState; 6],
    active_ramp: Option<EnvelopeState>,
    current_state_idx: usize,
    current_stage_time: f64,
    current_stage_level: f64,
    gate: bool,
    name: String,
    decay_level: f64,
    sustain_level: f64,
    classic: bool,
}

impl ExtendedADSREnvelope {
    /// Creates an envelope with the default patch's stage durations and levels.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(name, 0.05, 0.85, 0.3, 1.0, 0.3, 0.1)
    }

    /// Creates an envelope with stage durations in seconds and decay and sustain levels clamped to 0–1.
    pub fn from_attrs(name: impl Into<String>, attack_time: f64, decay_time: f64, decay_level: f64,
                      sustain_time: f64, sustain_level: f64, release_time: f64) -> Self {

        let dl = decay_level.clamp(0.0, 1.0);
        let sl = sustain_level.clamp(0.0, 1.0);

        let slope = |from: f64, to: f64, duration: f64| {
            if duration > 0.0 {
                (to - from) / (duration/DT)
            } else { 0.0 }
        };

        Self {
            stages: [
                EnvelopeState::Attack {
                    slope: slope(0.0, 1.0, attack_time),
                    duration: attack_time,
                },
                EnvelopeState::Decay {
                    slope: slope(1.0, dl, decay_time),
                    duration: decay_time,
                },
                EnvelopeState::Sustain {
                    slope: slope(dl, sl, sustain_time),
                    duration: sustain_time,
                },
                EnvelopeState::Release {
                    slope: slope(sl, 0.0, release_time),
                    duration: release_time,
                },
                EnvelopeState::Iddle,
                EnvelopeState::Retrigger {
                    slope: slope(sl, 0.0, 0.003),
                    duration: 0.003,
                },
            ],
            active_ramp: None,
            current_state_idx: 0, // Start!
            current_stage_time: 0.0,
            current_stage_level: 0.0,
            gate: false,
            name: name.into(),
            decay_level: dl,
            sustain_level: sl,
            classic: false,
        }
    }

    fn classic(
        name: impl Into<String>, attack: f64, decay: f64, level: f64, sustain: f64, release: f64,
    ) -> Self {
        let mut envelope = Self::from_attrs(name, attack, decay, level, sustain, level, release);
        envelope.classic = true;
        envelope.current_state_idx = 4;
        envelope
    }

    fn update_ramp(&mut self, index: usize, duration: f64, from: f64, target: f64) {
        let samples = (duration / DT).ceil().max(1.0);
        let stage = self.stages[index].with_ramp((target - from) / samples, duration);
        self.stages[index] = stage;
        if self.current_state_idx == index {
            self.active_ramp = Some(stage.with_ramp((target - self.current_stage_level) / samples, duration));
            self.current_stage_time = 0.0;
        }
    }

    /// Starts the attack from idle or retriggers the envelope from its current level.
    pub fn start(&mut self) {
        self.active_ramp = None;

        if matches!(self.current_state(), EnvelopeState::Iddle) {
            self.current_state_idx = 0;
            self.current_stage_time = 0.0;
            self.current_stage_level = 0.0;
            self.gate = true;
            self.skip_instant_stages();
            debug!("ExtendedADSREnvelope {} started from {}", self.name, self.current_state());
            return;
        }

        let retrigger_idx = self.stages.len() - 1;
        let duration = self.stages[retrigger_idx].duration();

        let slope = if duration > 0.0 {
            -self.current_stage_level * DT / duration
        } else {
            0.0
        };

        self.stages[retrigger_idx] = EnvelopeState::Retrigger { slope, duration};

        self.current_state_idx = retrigger_idx;
        self.current_stage_time = 0.0;
        self.gate = true;
        debug!("ExtendedADSREnvelope {} started from {}", self.name, self.current_state());
    }

    /// Returns the current envelope stage.
    pub fn current_state(&self) -> &EnvelopeState {
        self.active_ramp.as_ref().unwrap_or(&self.stages[self.current_state_idx])
    }

    /// Starts release from the current level during attack, decay, or sustain.
    pub fn release(&mut self) {

        debug!("ExtendedADSREnvelope {} released", self.name);

        let retriggering = matches!(self.current_state(), EnvelopeState::Retrigger { .. });
        if self.current_state_idx >= 3 && !(retriggering && self.classic) {
            return;
        }
        // Release if not released yet
        let duration = self.stages[3].duration();

        self.current_state_idx = 3;
        self.update_ramp(3, duration, self.sustain_level, 0.0);
        self.gate = false;
        self.skip_instant_stages();
    }

    fn advance_stage(&mut self) {
        self.active_ramp = None;
        if self.classic {
            match self.current_state() {
                EnvelopeState::Attack { .. } => self.current_stage_level = 1.0,
                EnvelopeState::Decay { .. } => self.current_stage_level = self.sustain_level,
                _ => {}
            }
        }
        match self.current_state() {
            EnvelopeState::Retrigger { .. } => {
                self.current_state_idx = 0;
                self.current_stage_level = 0.0;
            }
            EnvelopeState::Iddle => {}
            _ => {
                self.current_state_idx += 1;
                match *self.current_state() {
                    EnvelopeState::Release { duration, .. } => self.update_ramp(3, duration, self.sustain_level, 0.0),
                    EnvelopeState::Iddle => self.current_stage_level = 0.0,
                    _ => {}
                }
            }
        }
        self.current_stage_time = 0.0;
    }

    fn skip_instant_stages(&mut self) {
        if self.classic {
            while self.current_state().duration() <= 0.0 {
                self.advance_stage();
            }
        }
    }

    /// Fills the output buffer with envelope samples and advances the current stage as needed.
    pub fn apply(&mut self, out: &mut [f32]) {

        let mut step: usize = 0;
        let mut current_slope = self.current_state().slope();
        let mut current_duration = self.current_state().duration();
        while step < out.len() {
            self.current_stage_level += current_slope;
            out[step] = self.current_stage_level as f32;
            self.current_stage_time += DT;
            if self.current_stage_time >= current_duration {
                self.advance_stage();
                if self.classic {
                    out[step] = self.current_stage_level as f32;
                }
                self.skip_instant_stages();
                current_duration = self.current_state().duration();
                current_slope = self.current_state().slope();

                debug!("ExtendedADSREnvelope entered {} stage", self.current_state());
            }
            step += 1;
        }
    }
}

/// Selects whether a gate starts a one-shot decay or holds until release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnvelopeMode {
    Ad,
    Ar,
}

struct AdArEnvelope {
    envelope: ExtendedADSREnvelope,
    mode: EnvelopeMode,
}

impl AdArEnvelope {
    fn new(name: impl Into<String>, attack: f64, tail: f64, mode: EnvelopeMode) -> Self {
        let envelope = match mode {
            EnvelopeMode::Ad => ExtendedADSREnvelope::classic(name, attack, tail, 0.0, 0.0, 0.0),
            EnvelopeMode::Ar => ExtendedADSREnvelope::classic(name, attack, 0.0, 1.0, f64::INFINITY, tail),
        };
        Self { envelope, mode }
    }

    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Gate(open) => {
                self.envelope.gate = open;
                if open || self.mode == EnvelopeMode::Ar {
                    self.envelope.set_parameter(value);
                }
            }
            Parameter::Attack(_) => self.envelope.set_parameter(value),
            Parameter::Decay(_) if self.mode == EnvelopeMode::Ad => self.envelope.set_parameter(value),
            Parameter::Release(duration) if self.mode == EnvelopeMode::Ad => {
                self.envelope.set_parameter(Parameter::Decay(duration));
            }
            Parameter::Release(_) => self.envelope.set_parameter(value),
            Parameter::EnvelopeMode(mode) if mode != self.mode => self.set_mode(mode),
            _ => {}
        }
    }

    fn set_mode(&mut self, mode: EnvelopeMode) {
        let attack = self.envelope.stages[0].duration();
        let tail_stage = if self.mode == EnvelopeMode::Ad { 1 } else { 3 };
        let tail = self.envelope.stages[tail_stage].duration();
        let gate_open = self.envelope.gate;
        let name = std::mem::take(&mut self.envelope.name);
        *self = Self::new(name, attack, tail, mode);
        if gate_open { self.envelope.start(); }
    }
}

/// Starts in one-shot attack and decay mode.
pub struct ADEnvelope(AdArEnvelope);

impl ADEnvelope {
    pub fn new(name: impl Into<String>, attack_time: f64, decay_time: f64) -> Self {
        Self(AdArEnvelope::new(name, attack_time, decay_time, EnvelopeMode::Ad))
    }
}

impl Module for ADEnvelope {
    fn name(&self) -> &str { self.0.envelope.name() }

    fn set_parameter(&mut self, value: Parameter) { self.0.set_parameter(value); }

    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        self.0.envelope.sample(inputs, output);
    }
}

/// Starts in attack and release mode with a full level hold.
pub struct AREnvelope(AdArEnvelope);

impl AREnvelope {
    pub fn new(name: impl Into<String>, attack_time: f64, release_time: f64) -> Self {
        Self(AdArEnvelope::new(name, attack_time, release_time, EnvelopeMode::Ar))
    }
}

impl Module for AREnvelope {
    fn name(&self) -> &str { self.0.envelope.name() }

    fn set_parameter(&mut self, value: Parameter) { self.0.set_parameter(value); }

    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        self.0.envelope.sample(inputs, output);
    }
}

/// Attacks, decays to a flat sustain level, and holds until gate-off.
pub struct ADSREnvelope(ExtendedADSREnvelope);

impl ADSREnvelope {
    pub fn new(
        name: impl Into<String>, attack_time: f64, decay_time: f64, sustain_level: f64,
        release_time: f64,
    ) -> Self {
        Self(ExtendedADSREnvelope::classic(
            name, attack_time, decay_time, sustain_level, f64::INFINITY, release_time,
        ))
    }
}

impl Module for ADSREnvelope {
    fn name(&self) -> &str { self.0.name() }

    fn set_parameter(&mut self, value: Parameter) { self.0.set_parameter(value); }

    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        self.0.sample(inputs, output);
    }
}

impl Module for ExtendedADSREnvelope {
    /// Handles gate messages and updates envelope stage durations and levels.
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Gate(state) => {
                if state { self.start() }
                else { self.release() }
            }
            Parameter::Attack(duration) if valid_duration(duration) => self.update_ramp(0, duration, 0.0, 1.0),
            Parameter::Decay(duration) if valid_duration(duration) => {
                self.update_ramp(1, duration, 1.0, self.decay_level);
            }
            Parameter::DecayLevel(level) if !self.classic && level.is_finite() => {
                self.decay_level = level.clamp(0.0, 1.0);
                self.update_ramp(1, self.stages[1].duration(), 1.0, self.decay_level);
                self.update_ramp(2, self.stages[2].duration(), self.decay_level, self.sustain_level);
            }
            Parameter::SustainTime(duration) if !self.classic && valid_duration(duration) => {
                self.update_ramp(2, duration, self.decay_level, self.sustain_level);
            }
            Parameter::SustainLevel(level) if level.is_finite() => {
                self.sustain_level = level.clamp(0.0, 1.0);
                if self.classic {
                    self.decay_level = self.sustain_level;
                    self.update_ramp(1, self.stages[1].duration(), 1.0, self.sustain_level);
                    if self.current_state_idx == 2 {
                        self.current_stage_level = self.sustain_level;
                    }
                } else {
                    self.update_ramp(2, self.stages[2].duration(), self.decay_level, self.sustain_level);
                }
            }
            Parameter::Release(duration) if valid_duration(duration) => {
                self.update_ramp(3, duration, self.sustain_level, 0.0);
            }
            _ => {}
        }
        self.skip_instant_stages();
    }

    /// Returns the name of the envelope module.
    fn name(&self) -> &str { return &self.name; }

    /// Writes the next block of envelope samples to the output buffer.
    fn sample(&mut self, _inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {

        // ---------- Write the envelope signal to the output buffer
        self.apply(output);
    }
}

fn valid_duration(duration: f64) -> bool {
    duration.is_finite() && duration >= 0.0
}

impl fmt::Display for ExtendedADSREnvelope {
    /// Writes a summary of the configured stages and the reported current stage.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut t_start = 0.0;
        for stage in &self.stages {
            let (name, slope, duration) = match stage {
                EnvelopeState::Attack { slope, duration } =>
                    ("Attack", *slope, *duration),
                EnvelopeState::Decay { slope, duration } =>
                    ("Decay", *slope, *duration),
                EnvelopeState::Sustain { slope, duration } =>
                    ("Sustain", *slope, *duration),
                EnvelopeState::Release { slope, duration } =>
                    ("Release", *slope, *duration),
                EnvelopeState::Iddle => continue,
                EnvelopeState::Retrigger{ slope, duration } =>
                    ("Release", *slope, *duration),
            };

            let t_stop = t_start + duration;
            writeln!(f, "{name:7}: from {t_start:.3} to {t_stop:.3} [s], slope {:.3}/[ms]", (slope*1000.0))?;
            t_start = t_stop;
        }

        let current = match self.current_state_idx {
            0 => "Attack",
            1 => "Decay",
            2 => "Sustain",
            3 => "Release",
            _ => "Idle",
        };

        write!(f, "Currently at: {current:7}")
    }
}
