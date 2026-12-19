use std::io;
use std::sync::mpsc::SyncSender;
use std::thread;
use std::time::{Duration, Instant};

use toml::{Table, Value};

use crate::io_utils::{read_note, read_targets};
use crate::modules::{Parameter, RtMessage};

/// Represents a single step in a music [`Sequencer`]
#[derive(Debug, Clone, Copy)]
pub struct Step {
    /// Frequency in hertz for this step. A value of 0.0 indicates a rest.
    pub frequency: f64,
    /// The fraction of the time this [`Step`] actually plays sound
    ///
    /// 0.0 = rest, 1.0 = full step
    pub gate: f64,
}


const DEFAULT_BEATS_PER_BAR: u32 = 4;

/// Returns the duration of a single `Sequencer` step in seconds.
///
/// This is computed based on the tempo in beats per minute, the number of beats per bar, and the number of steps in the sequence.
fn seconds_per_step(bpm: f64, beats_per_bar: u32, steps: usize) -> f64 {
    60.0 / bpm * f64::from(beats_per_bar) / steps as f64
}

fn read_number(table: &Table, key: &str) -> Option<f64> {
    let value = table.get(key)?;
    value
        .as_float()
        .or_else(|| value.as_integer().map(|value| value as f64))
        .filter(|value| value.is_finite())
}

fn invalid_data(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub struct Sequencer {
    tx: SyncSender<RtMessage>,
    frequency_ports: Vec<String>,
    gate_ports: Vec<String>,
    steps: Vec<Step>,
    bpm: f64,
    beats_per_bar: u32,
}

impl Sequencer {
    pub fn new(tx: SyncSender<RtMessage>) -> Self {
        Self {
            tx,
            frequency_ports: Vec::new(),
            gate_ports: Vec::new(),
            steps: vec![Step { frequency: 0.0, gate: 0.0}; 8],
            bpm: 120.0,
            beats_per_bar: DEFAULT_BEATS_PER_BAR,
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
        self.steps.resize(count, Step { frequency: 0.0, gate: 0.0});
    }

    pub fn set_step(&mut self, index: usize, frequency: f64, gate: f64) {
        self.steps[index] = Step { frequency, gate: gate.clamp(0.0, 1.0)};
    }

    pub fn set_steps(&mut self, steps: Vec<(f64, f64)>) {
        assert!(!steps.is_empty(), "Sequencer requires at least one step");

        self.steps = steps
            .into_iter()
            .map(|(frequency, gate)| Step { frequency, gate: gate.clamp(0.0, 1.0)}).collect();
    }

    fn send_frequency(&self, frequency: f64) {
        for module in &self.frequency_ports {
            let _ = self.tx.send(RtMessage::new(module.clone(), Parameter::Frequency(frequency)));
        }
    }

    fn send_gate(&self, state: bool) {
        for module in &self.gate_ports {
            let _ = self.tx.send(RtMessage::new(module.clone(), Parameter::Gate(state)));
        }
    }

    pub fn run(&self) {
        let step_duration = Duration::from_secs_f64(seconds_per_step(
            self.bpm,
            self.beats_per_bar,
            self.steps.len(),
        ));

        let mut gate_open = false;
        let mut next_step = Instant::now();

        loop {
            for step in &self.steps {
                let gate_duration = step_duration.mul_f64(step.gate);

                if step.gate > 0.0 {
                    // Update pitch even when the gate is already open.
                    self.send_frequency(step.frequency);

                    if !gate_open {
                        self.send_gate(true);
                        gate_open = true;
                    }
                } else if gate_open {
                    // Rest: close the gate.
                    self.send_gate(false);
                    gate_open = false;
                }

                // Wait until the gate should close.
                next_step += gate_duration;
                let now = Instant::now();

                if next_step > now {
                    thread::sleep(next_step - now);
                }

                if step.gate < 1.0 && gate_open {
                    self.send_gate(false);
                    gate_open = false;
                }

                // Wait until the next step.
                next_step += step_duration - gate_duration;
                let now = Instant::now();

                if next_step > now {
                    thread::sleep(next_step - now);
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct SequencerConfig {
    pub bpm: f64,
    pub steps: Vec<Step>,
    pub frequency_targets: Vec<String>,
    pub gate_targets: Vec<String>,
}

impl SequencerConfig {
    /// Constructs a sequencer that sends its configured steps and routes.
    pub fn build(self, tx: SyncSender<RtMessage>) -> io::Result<Sequencer> {
        self.validate_timing()?;
        for (index, step) in self.steps.iter().enumerate() {
            if !step.frequency.is_finite() || step.frequency < 0.0 {
                return Err(invalid_data(format!(
                    "steps[{index}].frequency must be a nonnegative finite number"
                )));
            }
            if !(0.0..=1.0).contains(&step.gate) {
                return Err(invalid_data(format!("steps[{index}].gate must be in 0..=1")));
            }
        }
        Ok(Sequencer {
            tx,
            frequency_ports: self.frequency_targets,
            gate_ports: self.gate_targets,
            steps: self.steps,
            bpm: self.bpm,
            beats_per_bar: DEFAULT_BEATS_PER_BAR,
        })
    }

    /// Reads a sequencer table with a tempo and a nonempty sequence of steps.
    /// Omitted target lists are empty.
    pub fn from_toml_table(table: &Table) -> io::Result<Self> {
        let bpm = read_number(table, "bpm")
            .filter(|&bpm| bpm > 0.0)
            .ok_or_else(|| invalid_data("bpm must be a positive finite number"))?;
        let steps = table
            .get("steps")
            .and_then(Value::as_array)
            .filter(|steps| !steps.is_empty())
            .ok_or_else(|| invalid_data("steps must be a nonempty array"))?;
        let steps = steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let step = step
                    .as_table()
                    .ok_or_else(|| invalid_data(format!("steps[{index}] must be a table")))?;
                let note = read_note(step, "note", "frequency")
                    .map_err(|error| invalid_data(format!("steps[{index}]: {error}")))?;
                let frequency = note.or_else(|| read_number(step, "frequency"))
                    .filter(|&value| value >= 0.0)
                    .ok_or_else(|| {
                        invalid_data(format!(
                            "steps[{index}].frequency must be a nonnegative finite number"
                        ))
                    })?;
                let gate = read_number(step, "gate")
                    .filter(|value| (0.0..=1.0).contains(value))
                    .ok_or_else(|| invalid_data(format!("steps[{index}].gate must be in 0..=1")))?;
                Ok(Step { frequency, gate })
            })
            .collect::<io::Result<Vec<_>>>()?;

        let config = Self {
            bpm,
            steps,
            frequency_targets: read_targets(table, "frequency_targets")?,
            gate_targets: read_targets(table, "gate_targets")?,
        };
        config.validate_timing()?;
        Ok(config)
    }

    fn validate_timing(&self) -> io::Result<()> {
        if !self.bpm.is_finite() || self.bpm <= 0.0 {
            return Err(invalid_data("bpm must be a positive finite number"));
        }
        if self.steps.is_empty() {
            return Err(invalid_data("steps must be a nonempty array"));
        }
        let seconds = seconds_per_step(self.bpm, DEFAULT_BEATS_PER_BAR, self.steps.len());
        Duration::try_from_secs_f64(seconds)
            .ok()
            .filter(|duration| {
                !duration.is_zero() && Instant::now().checked_add(*duration).is_some()
            })
            .ok_or_else(|| invalid_data("bpm and step count give an unsupported step duration"))?;
        Ok(())
    }
}
