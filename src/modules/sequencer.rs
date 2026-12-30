use std::collections::HashMap;
use std::io;
use std::sync::{mpsc::SyncSender, Arc};

use crate::modules::{Input, Module, Parameter, RtMessage};
use crate::playback_state::SequencerActivity;
use crate::settings::SAMPLING_RATE;

/// Represents a single step in a music [`Sequencer`]
#[derive(Debug, Clone, Copy)]
pub struct Step {
    /// Frequency in hertz for this step.
    ///
    /// This value is meaningless if [`Step::gate`] is 0.0 (a rest).
    pub frequency: f64,
    /// The fraction of the time this [`Step`] actually plays sound
    ///
    /// 0.0 = rest, 1.0 = full step
    pub gate: f64,
    /// When set to `false`, this step is skipped during playback.
    ///
    /// This allows for skipping a step without actually removing it from the sequence.
    pub is_enabled: bool,
}

impl Default for Step {
    fn default() -> Self {
        Self { frequency: 0.0, gate: 0.0, is_enabled: true }
    }
}

const DEFAULT_BEATS_PER_BAR: usize = 4;

/// Returns the number of audio frames in a bar at the given tempo and time signature.
///
/// Uses the global [`SAMPLING_RATE`] constant to convert from seconds to frames.
fn frames_per_bar(bpm: f64, beats_per_bar: usize) -> f64 {
    60.0 * SAMPLING_RATE / bpm * beats_per_bar as f64
}


fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub struct Sequencer {
    tx: SyncSender<RtMessage>,
    frequency_ports: Vec<String>,
    gate_ports: Vec<String>,
    steps: Vec<Step>,
    /// Tempo in beats per minute (BPM)
    bpm: f64,
    /// Number of steps per beat (time signature)
    steps_per_beat: usize,
    current_step: usize,
    phase: f64,
    gate_open: bool,
    name: String,
    activity: Arc<SequencerActivity>,
}

impl Module for Sequencer {
    fn set_parameter(&mut self, value: Parameter) {
        match value {
            Parameter::Bpm(bpm) => self.set_bpm(bpm),
            Parameter::StepsPerBeat(beats) => self.steps_per_beat = beats,
            Parameter::StepFrequency(index, frequency) if frequency.is_finite() && frequency >= 0.0 => {
                if let Some(step) = self.steps.get_mut(index) {
                    step.frequency = frequency;
                }
            }
            Parameter::StepGate(index, gate) if (0.0..=1.0).contains(&gate) => {
                if let Some(step) = self.steps.get_mut(index) {
                    step.gate = gate;
                }
            }
            Parameter::StepEnabled(index, enabled) => {
                if let Some(step) = self.steps.get_mut(index) {
                    step.is_enabled = enabled;
                }
            }
            _ => {}
        }
    }

    fn name(&self) -> &str { &self.name }

    fn sample(&mut self, _inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {

        // Advance to the next step if the current one has ended.
        let crossed_boundary = self.phase >= 1.0;
        let index = if crossed_boundary {
            self.phase -= 1.0;
            self.current_step + 1
        } else {
            self.current_step
        };

        // Find the first enabled step, including the requested one.
        let Some(next_step) = self.first_enabled_step(index) else {
            if self.gate_open {
                self.send_gate(false);
                self.gate_open = false;
            }
            self.phase = 0.0;
            self.activity.clear();
            return;
        };

        // Handle a step disabled during playback.
        let changed_step = next_step != self.current_step;
        if changed_step {
            if !self.steps[self.current_step].is_enabled {
                self.phase = 0.0;
            }
            self.current_step = next_step;
        }

        // Reevaluate the gate using the current step parameters.
        let step = &self.steps[self.current_step];
        let gate = self.phase < step.gate;

        if gate && (crossed_boundary || changed_step || !self.gate_open) {
            self.send_frequency(step.frequency);
        }
        if gate != self.gate_open {
            self.send_gate(gate);
            self.gate_open = gate;
        }

        if gate != self.gate_open {
            if gate { self.send_frequency(step.frequency); }
            self.send_gate(gate);
            self.gate_open = gate;
        }

        self.activity.set_step(self.current_step, self.gate_open);

        // Advance the clock by one audio block.
        self.phase += output.len() as f64 * self.bpm * self.steps_per_beat as f64 / (60.0 * SAMPLING_RATE);
    }
}


impl Sequencer {
    pub fn new(name: impl Into<String>, tx: SyncSender<RtMessage>) -> Self {
        Self {
            tx,
            frequency_ports: Vec::new(),
            gate_ports: Vec::new(),
            steps: vec![Step::default(); 8],
            bpm: 120.0,
            steps_per_beat: DEFAULT_BEATS_PER_BAR,
            current_step: 0,
            phase: 0.0,
            gate_open: false,
            name: name.into(),
            activity: Arc::default(),
        }
    }

    pub(crate) fn from_attrs(
        name: impl Into<String>, tx: SyncSender<RtMessage>, bpm: f64, beats_per_bar: usize, steps: Vec<Step>,
        activity: Arc<SequencerActivity>,
    ) -> Self {
        assert!(bpm > 0.0);
        Self {
            tx,
            frequency_ports: Vec::new(),
            gate_ports: Vec::new(),
            steps,
            bpm,
            steps_per_beat: beats_per_bar,
            current_step: 0,
            phase: 0.0,
            gate_open: false,
            name: name.into(),
            activity,
        }
    }

    pub fn connect_frequency(&mut self, name: impl Into<String>) {
        self.frequency_ports.push(name.into());
    }

    pub fn connect_gate(&mut self, name: impl Into<String>) {
        self.gate_ports.push(name.into());
    }

    pub fn set_bpm(&mut self, bpm: f64) {
        assert!(bpm > 0.0);
        self.bpm = bpm;
    }

    pub fn set_steps_per_bar(&mut self, count: usize) {

        assert!(count > 0);
        self.steps.resize(count, Step::default() );
    }

    pub fn set_step(&mut self, index: usize, frequency: f64, gate: f64) {
        self.steps[index] = Step { frequency, gate: gate.clamp(0.0, 1.0), is_enabled: true };
    }

    pub fn set_steps(&mut self, steps: Vec<(f64, f64)>) {
        assert!(!steps.is_empty(), "Sequencer requires at least one step");

        self.steps = steps
            .into_iter().map(
                |(frequency, gate)| Step { frequency, gate: gate.clamp(0.0, 1.0), is_enabled: true}
            ).collect();
    }

    fn first_enabled_step(&self, index_inclusive: usize) -> Option<usize> {

        let n = self.steps.len();
        (0..n)
            .map(|offset| (index_inclusive + offset) % n)
            .find(|&index| self.steps[index].is_enabled)
    }

    // TODO: Handle the result
    fn send_frequency(&self, frequency: f64) {
        for target in &self.frequency_ports {
            self.tx.send(RtMessage::new(target, Parameter::Frequency(frequency))).ok();
        }
    }

    // TODO: Handle the result
    fn send_gate(&self, gate_state: bool) {
        for target in &self.gate_ports {
            self.tx.send(RtMessage::new(target, Parameter::Gate(gate_state))).ok();
        }
    }
}
