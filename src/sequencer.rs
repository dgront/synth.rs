use std::io;
use std::sync::mpsc::SyncSender;
use std::thread;
use std::time::{Duration, Instant};

use toml::{Table, Value};

use crate::io_utils::{read_note, read_targets};
use crate::modules::{Parameter, RtMessage};
use crate::settings::SAMPLING_RATE;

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

/// Returns the number of audio frames in a bar at the given tempo and time signature.
///
/// Uses the global [`SAMPLING_RATE`] constant to convert from seconds to frames.
fn frames_per_bar(bpm: f64, beats_per_bar: u32) -> f64 {
    60.0 * SAMPLING_RATE / bpm * f64::from(beats_per_bar)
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
    playhead: Playhead,
}

/// Tracks a sequencer's position and gate state during playback.
///
/// Frame indices are counted from the start of playback, across all bars.
#[derive(Clone, Copy, Default)]
struct Playhead {
    /// The index of the step the sequencer is currently on.
    ///
    /// E.g. with 4 steps per bar when the counter is 25 we have 7th bar step index 1 (the second step of bar 7).
    step: u64,
    /// The absolute index of a frame (sample) the event is scheduled to occur at.
    ///
    /// Since events are executed after each block of samples, this event will take place
    /// at the first sample of the next block; this happens every
    /// [`BUFFER_FRAMES`](crate::settings::BUFFER_FRAMES) frames.
    step_frame_index: u64,
    /// Fraction of the step's duration that the gate is scheduled to remain open.
    ///
    /// E.g. with `gate = 0.5`, the gate is scheduled to close halfway through the step.
    /// A full-length gate leaves this as `None`.
    gate_close_frame: Option<u64>,
    /// Whether the sequencer's gate is currently open.
    ///
    /// A sounding step updates the pitch while an open gate stays open. A rest closes an open gate.
    gate_open: bool,
}

impl Playhead {

    /// Returns the scheduled sample index of the next event.
    ///
    /// That’s the pending gate-off if there is one, otherwise the start of the next sequencer step.
    /// The synth applies it at the first audio block boundary at or after that index
    fn next_event_sample(&self) -> u64 {
        self.gate_close_frame.unwrap_or(self.step_frame_index)
    }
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
            playhead: Playhead::default(),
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

    /// Returns the absolute index of the next event, or `u64::MAX` for an empty sequence.
    pub fn next_event_frame(&self) -> u64 {
        if self.steps.is_empty() { u64::MAX } else { self.playhead.next_event_sample() }
    }

    /// Emits all events due through `frame` on a shared audio timeline.
    ///
    pub fn advance_to(&mut self, frame: u64, emit: impl FnMut(&str, Parameter)) {
        let mut playhead = self.playhead;
        self.advance(&mut playhead, frame, emit);
        self.playhead = playhead;
    }

    fn advance(&self, playhead: &mut Playhead, frame: u64, mut emit: impl FnMut(&str, Parameter)) {
        if self.steps.is_empty() { return; }

        let bar_frames = frames_per_bar(self.bpm, self.beats_per_bar);
        let steps = self.steps.len() as f64;
        let step_frames = bar_frames / steps;
        assert!((1.0..u64::MAX as f64).contains(&step_frames), "unsupported sequencer step duration");
        // Round absolute bar positions so tracks with different step counts share downbeats.
        let frame_at_step = |step: f64| (step / steps * bar_frames).round() as u64;
        loop {
            let next = playhead.next_event_sample();
            if next > frame || next == u64::MAX {
                break;
            }
            if playhead.gate_close_frame.take().is_some() {
                for target in &self.gate_ports {
                    emit(target, Parameter::Gate(false));
                }
                playhead.gate_open = false;
                continue;
            }

            let step = self.steps[(playhead.step % self.steps.len() as u64) as usize];
            let gate_open = step.gate > 0.0;
            if gate_open {
                for target in &self.frequency_ports {
                    emit(target, Parameter::Frequency(step.frequency));
                }
            }
            if gate_open != playhead.gate_open {
                for target in &self.gate_ports {
                    emit(target, Parameter::Gate(gate_open));
                }
                playhead.gate_open = gate_open;
            }

            if gate_open && step.gate < 1.0 {
                playhead.gate_close_frame = Some(frame_at_step(playhead.step as f64 + step.gate));
            }
            playhead.step += 1;
            playhead.step_frame_index = frame_at_step(playhead.step as f64);
        }
    }

    /// Runs a standalone sequencer using the system clock.
    pub fn run(&self) {
        if self.steps.is_empty() { return; }
        let start = Instant::now();
        let mut playhead = Playhead::default();
        loop {
            let frame = playhead.next_event_sample();
            if frame == u64::MAX {
                return;
            }
            let offset = Duration::from_secs_f64(frame as f64 / SAMPLING_RATE);
            let Some(deadline) = start.checked_add(offset) else {
                return;
            };
            if let Some(wait) = deadline.checked_duration_since(Instant::now()) {
                thread::sleep(wait);
            }
            let mut disconnected = false;
            self.advance(&mut playhead, frame, |target, value| {
                disconnected |= self.tx.send(RtMessage::new(target, value)).is_err();
            });
            if disconnected { return; }
        }
    }
}

#[derive(Debug)]
pub struct SequencerConfig {
    pub bpm: f64,
    pub beats_per_bar: u32,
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
            beats_per_bar: self.beats_per_bar,
            playhead: Playhead::default(),
        })
    }

    /// Reads a sequencer table with a tempo and a step array. An empty array keeps the track idle.
    /// Omitted target lists are empty and `beats_per_bar` defaults to four.
    pub fn from_toml_table(table: &Table) -> io::Result<Self> {
        let bpm = read_number(table, "bpm")
            .filter(|&bpm| bpm > 0.0)
            .ok_or_else(|| invalid_data("bpm must be a positive finite number"))?;
        let beats_per_bar = match table.get("beats_per_bar") {
            Some(value) => value.as_integer().and_then(|beats| u32::try_from(beats).ok())
                .filter(|&beats| beats > 0)
                .ok_or_else(|| invalid_data("beats_per_bar must be a positive integer"))?,
            None => DEFAULT_BEATS_PER_BAR,
        };
        let steps = table
            .get("steps")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid_data("steps must be an array"))?;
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
            beats_per_bar,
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
        if self.beats_per_bar == 0 {
            return Err(invalid_data("beats_per_bar must be a positive integer"));
        }
        if self.steps.is_empty() {
            return Ok(());
        }
        let frames = frames_per_bar(self.bpm, self.beats_per_bar) / self.steps.len() as f64;
        if !(1.0..u64::MAX as f64).contains(&frames) {
            return Err(invalid_data("bpm, beats_per_bar, and step count give an unsupported step duration"));
        }
        Ok(())
    }
}
