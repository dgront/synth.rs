use std::{collections::HashMap, fs, io, path::Path};
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use toml::{Table, Value};

use super::module::channel_number;
use super::noise::{DENSITY_RANGE, RATE_RANGE};
use super::{
    BiquadFilter, Chorus, Distortion, DistortionMode, Envelope, EnvelopeMode, FilterMode, Freeverb, LFO,
    LowPassFilter, Mixer, Module, Noise, NoiseColor, Oscillator, OscillatorBank, Parameter, RtMessage, UnisonOscillator,
    VCA,
};
use crate::io_utils::{invalid_data, number, read_note, text};
use crate::notes::Note;
use crate::playback_state::{MixerActivity, PlaybackState, SequencerActivity};
use crate::settings::SAMPLING_RATE;
use crate::sound::SoundWave;
use crate::{Sequencer, Step};

/// Initial settings for a synthesizer module.
#[derive(Debug)]
pub enum ModuleConfig {
    /// Settings for a bank of detuned oscillators.
    UnisonOscillator {
        name: String,
        n_voices: usize,
        /// Base frequency in Hz for the unison oscillator. The detuned voices are spread around this frequency.
        frequency: f64,
        /// Maximum detuning in semitones on either side of the base pitch.
        detune_fraction: f64,
        gate: bool,
        waveform: SoundWave,
        bandlimited: bool,
    },
    Oscillator {
        name: String,
        frequency: f64,
        frequency_ratio: f64,
        gate: bool,
        waveform: SoundWave,
        bandlimited: bool,
    },
    OscillatorBank {
        name: String,
        frequency: f64,
        frequency_ratio: f64,
        intervals: Vec<f64>,
        gains: HashMap<usize, f32>,
        gate: bool,
        waveform: SoundWave,
        bandlimited: bool,
    },
    LFO {
        name: String,
        frequency: f64,
        depth: f64,
        gate: bool,
        waveform: SoundWave,
    },
    Noise {
        name: String,
        color: NoiseColor,
        rate: f64,
        density: f64,
    },
    Envelope {
        name: String,
        mode: EnvelopeMode,
        attack_time: f64,
        decay_time: f64,
        decay_level: f64,
        sustain_time: f64,
        sustain_level: f64,
        release_time: f64,
    },
    Chorus {
        name: String,
        frequency: f64,
        depth: f64,
        mix: f64,
    },
    Distortion {
        name: String,
        mode: DistortionMode,
        drive: f64,
        mix: f64,
    },
    Freeverb {
        name: String,
        room_size: f64,
        damping: f64,
        mix: f64,
    },
    Mixer {
        name: String,
        gains: HashMap<usize, f32>,
    },
    LowPassFilter {
        name: String,
        cutoff: f64,
        depth: f64,
    },
    BiquadFilter {
        name: String,
        mode: FilterMode,
        cutoff: f64,
        resonance: f64,
        depth: f64,
    },
    VCA {
        name: String,
        gain: f64,
    },
    Sequencer {
        bpm: f64,
        steps_per_beat: usize,
        steps: Vec<Step>,
        frequency_targets: Vec<String>,
        gate_targets: Vec<String>,
        name: String,
    }
}

impl ModuleConfig {
    /// Returns the name used to route audio and control messages to this module.
    pub fn name(&self) -> &str {
        match self {
            Self::UnisonOscillator { name, .. }
            | Self::Oscillator { name, .. }
            | Self::OscillatorBank { name, .. }
            | Self::LFO { name, .. }
            | Self::Noise { name, .. }
            | Self::Envelope { name, .. }
            | Self::Chorus { name, .. }
            | Self::Distortion { name, .. }
            | Self::Freeverb { name, .. }
            | Self::Mixer { name, .. }
            | Self::LowPassFilter { name, .. }
            | Self::BiquadFilter { name, .. }
            | Self::Sequencer { name, .. }
            | Self::VCA { name, .. } => name,
        }
    }

    /// Constructs the DSP module with the configured initial settings.
    pub fn build(self, tx: SyncSender<RtMessage>) -> io::Result<Box<dyn Module>> {
        self.build_with_activity(tx, &mut PlaybackState::default(), std::iter::empty())
    }

    pub(crate) fn build_with_activity(
        self, tx: SyncSender<RtMessage>, playback: &mut PlaybackState, mixer_channels: impl Iterator<Item = usize>,
    ) -> io::Result<Box<dyn Module>> {
        let module: Box<dyn Module> = match self {
            Self::UnisonOscillator { name, n_voices, frequency, detune_fraction, gate, waveform, bandlimited } => {
                if n_voices == 0 {
                    return Err(invalid_data("n_voices must be a positive integer"));
                }
                let mut oscillator = UnisonOscillator::try_from_attrs(
                    name, n_voices, frequency, detune_fraction, waveform, bandlimited,
                )
                .map_err(io::Error::other)?;
                oscillator.set_gate(gate);
                Box::new(oscillator)
            }
            Self::Oscillator { name, frequency, frequency_ratio, gate, waveform, bandlimited } => {
                Box::new(Oscillator::from_attrs(
                    frequency_ratio, frequency, gate, waveform, name, bandlimited,
                ))
            }
            Self::OscillatorBank { name, frequency, frequency_ratio, intervals, gains, gate, waveform, bandlimited } => {
                let mut bank = OscillatorBank::from_attrs(name, frequency, &intervals, gains, bandlimited)?;
                bank.set_parameter(Parameter::FrequencyRatio(frequency_ratio));
                bank.set_parameter(Parameter::Waveform(waveform));
                bank.set_parameter(Parameter::Gate(gate));
                Box::new(bank)
            }
            Self::LFO { name, frequency, depth, gate, waveform } => {
                Box::new(LFO::from_attrs(name, frequency, depth, gate, waveform))
            }
            Self::Noise { name, color, rate, density } => Box::new(Noise::from_attrs(name, color, rate, density)),
            Self::Envelope {
                name, mode, attack_time, decay_time, decay_level, sustain_time, sustain_level, release_time,
            } => Box::new(match mode {
                EnvelopeMode::AD => Envelope::ad(name, attack_time, decay_time),
                EnvelopeMode::AR => Envelope::ar(name, attack_time, release_time),
                EnvelopeMode::ADSR => Envelope::adsr(name, attack_time, decay_time, sustain_level, release_time),
                EnvelopeMode::ExtendedADSR => Envelope::extended_adsr(
                    name, attack_time, decay_time, decay_level, sustain_time, sustain_level, release_time,
                ),
            }),
            Self::Chorus { name, frequency, depth, mix } => {
                let mut chorus = Chorus::new(name);
                chorus.set_frequency(frequency);
                chorus.set_depth(depth);
                chorus.set_mix(mix);
                Box::new(chorus)
            }
            Self::Distortion { name, mode, drive, mix } => Box::new(Distortion::from_attrs(name, mode, drive, mix)),
            Self::Freeverb { name, room_size, damping, mix } => {
                Box::new(Freeverb::from_attrs(name, room_size, damping, mix))
            }
            Self::Mixer { name, gains } => {
                let channels = mixer_channels.chain(gains.keys().copied().filter(|&channel| channel > 0));
                let activity = Arc::new(MixerActivity::new(channels));
                playback.mixers.insert(name.clone(), Arc::clone(&activity));
                Box::new(Mixer::from_attrs(name, gains, activity))
            }
            Self::LowPassFilter { name, cutoff, depth } => {
                Box::new(LowPassFilter::from_attrs(name, cutoff, depth))
            }
            Self::BiquadFilter { name, mode, cutoff, resonance, depth } => {
                Box::new(BiquadFilter::from_attrs(name, cutoff, resonance, depth, mode))
            }
            Self::Sequencer { bpm, steps_per_beat, steps, frequency_targets, gate_targets, name } => {
                let activity = Arc::new(SequencerActivity::default());
                playback.sequencers.insert(name.clone(), Arc::clone(&activity));
                let mut sequencer = Box::new(Sequencer::from_attrs(name, tx, bpm, steps_per_beat, steps, activity));
                frequency_targets.iter().for_each(|target| sequencer.connect_frequency(target));
                gate_targets.iter().for_each(|target| sequencer.connect_gate(target));
                sequencer
            }
            Self::VCA { name, gain } => Box::new(VCA::from_attrs(gain, name)),
        };
        Ok(module)
    }

    /// Parses a standalone TOML module section containing its `kind` and settings.
    pub fn from_toml(section: &str) -> io::Result<Self> {
        let table = section
            .parse::<Table>()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        Self::from_toml_table(&table)
    }

    /// Decodes one module table. Unison defaults to a sine wave and a closed gate.
    pub fn from_toml_table(table: &Table) -> io::Result<Self> {
        let kind = text(table, "kind")?;
        let name = text(table, "name")?.to_owned();

        Ok(match kind {
            "unison_oscillator" => Self::UnisonOscillator {
                name,
                n_voices: positive_usize(table, "n_voices")?,
                frequency: read_note(table, "note", "frequency")?,
                detune_fraction: number(table, "detune_fraction")?,
                gate: if table.contains_key("gate") { gate(table)? } else { false },
                waveform: if table.contains_key("waveform") {
                    waveform(table)?
                } else {
                    SoundWave::Sine     // --- sin() is the default
                },
                bandlimited: bandlimited(table)?,
            },
            "oscillator" => Self::Oscillator {
                name,
                frequency: read_note(table, "note", "frequency")?,
                frequency_ratio: if table.contains_key("frequency_ratio") {
                    number(table, "frequency_ratio")?
                } else {
                    0.0
                },
                gate: gate(table)?,
                waveform: waveform(table)?,
                bandlimited: bandlimited(table)?,
            },
            "oscillator_bank" => oscillator_bank_config(table, name)?,
            "lfo" => Self::LFO {
                name,
                frequency: number(table, "frequency")?,
                depth: number(table, "depth")?,
                gate: gate(table)?,
                waveform: waveform(table)?,
            },
            "noise" => noise_config(table, name)?,
            "envelope" => envelope_config(table, name)?,
            "chorus" => Self::Chorus {
                name,
                frequency: number(table, "frequency")?,
                depth: number(table, "depth")?,
                mix: number(table, "mix")?,
            },
            "distortion" => Self::Distortion {
                name,
                mode: if table.contains_key("mode") {
                    text(table, "mode")?.parse().map_err(|expected| invalid_data(format!("mode must be {expected}")))?
                } else {
                    DistortionMode::default()
                },
                drive: if table.contains_key("drive") { number(table, "drive")? } else { 1.0 },
                mix: if table.contains_key("mix") { number(table, "mix")? } else { 1.0 },
            },
            "freeverb" => Self::Freeverb {
                name,
                room_size: number(table, "room_size")?,
                damping: number(table, "damping")?,
                mix: number(table, "mix")?,
            },
            "mixer" => Self::Mixer { name, gains: mixer_gains(table)? },
            "low_pass_filter" => Self::LowPassFilter {
                name,
                cutoff: read_note(table, "note", "frequency")?,
                depth: number(table, "depth")?,
            },
            "biquad_filter" => Self::BiquadFilter {
                name,
                mode: if table.contains_key("mode") {
                    text(table, "mode")?.parse().map_err(|expected| invalid_data(format!("mode must be {expected}")))?
                } else {
                    FilterMode::default()
                },
                cutoff: read_note(table, "cutoff_note", "cutoff")?,
                resonance: number(table, "resonance")?,
                depth: number(table, "depth")?,
            },
            "vca" => Self::VCA {
                name,
                gain: number(table, "gain")?,
            },
            "sequencer" => {
                let bpm = number(table, "bpm")?;
                let steps_per_beat = positive_usize(table, "steps_per_beat")?;
                let steps = sequencer_steps(table)?;
                let frequency_targets = table.get("frequency_targets")
                    .and_then(Value::as_array)
                    .ok_or_else(|| invalid_data("frequency_targets must be an array"))?
                    .iter()
                    .map(|value| value.as_str().map(|s| s.to_owned())
                        .ok_or_else(|| invalid_data("frequency_targets must be an array of strings")))
                    .collect::<io::Result<Vec<String>>>()?;
                let gate_targets = table.get("gate_targets")
                    .and_then(Value::as_array)
                    .ok_or_else(|| invalid_data("gate_targets must be an array"))?
                    .iter()
                    .map(|value| value.as_str().map(|s| s.to_owned())
                        .ok_or_else(|| invalid_data("gate_targets must be an array of strings")))
                    .collect::<io::Result<Vec<String>>>()?;
                Self::Sequencer {
                    bpm,
                    steps_per_beat,
                    steps,
                    frequency_targets,
                    gate_targets,
                    name,
                }
            }
            _ => return Err(invalid_data(format!("unknown module kind {kind:?}"))),
        })
    }
}

/// Loads the `[[modules]]` entries of a TOML file in file order.
pub fn load_modules(path: &Path) -> io::Result<Vec<ModuleConfig>> {
    let patch = fs::read_to_string(path)?
        .parse::<Table>()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    modules_from_toml_table(&patch)
}

/// Decodes the `[[modules]]` entries of an already parsed TOML document.
pub fn modules_from_toml_table(patch: &Table) -> io::Result<Vec<ModuleConfig>> {

    let sections = patch
        .get("modules")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid_data("expected a modules array"))?;

    sections.iter().enumerate().map(|(index, section)| {
            let table = section
                .as_table()
                .ok_or_else(|| invalid_data(format!("modules[{index}] must be a table")))?;
            ModuleConfig::from_toml_table(table)
                .map_err(|error| invalid_data(format!("modules[{index}]: {error}")))
        })
        .collect()
}

// --- helper functions for reading module parameters from TOML tables ---

fn oscillator_bank_config(table: &Table, name: String) -> io::Result<ModuleConfig> {
    let (frequency, intervals) = if let Some(notes) = table.get("notes") {
        if ["note", "frequency", "intervals"].iter().any(|key| table.contains_key(*key)) {
            return Err(invalid_data("notes cannot be combined with note, frequency, or intervals"));
        }
        let notes = notes.as_array().ok_or_else(|| invalid_data("notes must be an array"))?;
        Note::intervals_from_notes(notes.iter().map(|note| note.as_str().unwrap_or_default()))
            .ok_or_else(|| invalid_data("notes must be a nonempty array of pitches with octaves"))?
    } else {
        if !table.contains_key("note") && !table.contains_key("frequency") {
            return Err(invalid_data("oscillator bank requires notes or a base frequency or note with intervals"));
        }
        let frequency = read_note(table, "note", "frequency")?;
        let intervals = table.get("intervals").and_then(Value::as_array).filter(|values| !values.is_empty())
            .ok_or_else(|| invalid_data("intervals must be a nonempty array"))?;
        let intervals = intervals.iter().map(|value| {
            value.as_float().or_else(|| value.as_integer().map(|n| n as f64)).filter(|n| n.is_finite())
                .ok_or_else(|| invalid_data("intervals must be finite numbers"))
        }).collect::<io::Result<Vec<_>>>()?;
        (frequency, intervals)
    };
    let gains = channel_gains(table, "gain_", "oscillator bank")?;
    if table.contains_key("gains") && (gains.len() != intervals.len() || gains.keys().any(|&i| i > intervals.len())) {
        return Err(invalid_data(format!("gains must specify gain_1 through gain_{}", intervals.len())));
    }

    Ok(ModuleConfig::OscillatorBank {
        name,
        frequency,
        frequency_ratio: if table.contains_key("frequency_ratio") { number(table, "frequency_ratio")? } else { 0.0 },
        intervals,
        gains,
        gate: gate(table)?,
        waveform: waveform(table)?,
        bandlimited: bandlimited(table)?,
    })
}

fn noise_config(table: &Table, name: String) -> io::Result<ModuleConfig> {
    let color = if table.contains_key("color") {
        text(table, "color")?.parse().map_err(|expected| invalid_data(format!("color must be {expected}")))?
    } else {
        NoiseColor::default()
    };
    let rate = if table.contains_key("rate") { number(table, "rate")? } else { SAMPLING_RATE };
    let density = if table.contains_key("density") { number(table, "density")? } else { 1.0 };
    if !RATE_RANGE.contains(&rate) {
        return Err(invalid_data(format!("rate must be between 0.1 and {SAMPLING_RATE} Hz")));
    }
    if !DENSITY_RANGE.contains(&density) {
        return Err(invalid_data("density must be in 0..=1"));
    }
    Ok(ModuleConfig::Noise { name, color, rate, density })
}

fn envelope_config(table: &Table, name: String) -> io::Result<ModuleConfig> {
    let mode = text(table, "mode")?.parse().map_err(|expected| invalid_data(format!("mode must be {expected}")))?;
    let extended = mode == EnvelopeMode::ExtendedADSR;
    if !extended && (table.contains_key("decay_level") || table.contains_key("sustain_time")) {
        return Err(invalid_data("decay_level and sustain_time require mode = \"extended_adsr\""));
    }

    let read = |key, used| if used { number(table, key) } else { Ok(0.0) };
    Ok(ModuleConfig::Envelope {
        name,
        mode,
        attack_time: number(table, "attack_time")?,
        decay_time: read("decay_time", mode != EnvelopeMode::AR)?,
        decay_level: read("decay_level", extended)?,
        sustain_time: read("sustain_time", extended)?,
        sustain_level: read("sustain_level", matches!(mode, EnvelopeMode::ADSR | EnvelopeMode::ExtendedADSR))?,
        release_time: read("release_time", mode != EnvelopeMode::AD)?,
    })
}

fn positive_usize(table: &Table, key: &str) -> io::Result<usize> {
    let value = table.get(key).and_then(Value::as_integer).filter(|&value| value > 0);
    value.and_then(|value| usize::try_from(value).ok())
        .ok_or_else(|| invalid_data(format!("{key} must be a positive integer")))
}

fn gate(table: &Table) -> io::Result<bool> {
    table.get("gate").and_then(Value::as_bool)
        .ok_or_else(|| invalid_data("gate must be a boolean"))
}

fn bandlimited(table: &Table) -> io::Result<bool> {
    match table.get("bandlimited") {
        Some(value) => value.as_bool().ok_or_else(|| invalid_data("bandlimited must be a boolean")),
        None => Ok(true),
    }
}

fn waveform(table: &Table) -> io::Result<SoundWave> {
    text(table, "waveform")?.parse()
        .map_err(|expected| invalid_data(format!("waveform must be {expected}")))
}

fn mixer_gains(table: &Table) -> io::Result<HashMap<usize, f32>> {
    channel_gains(table, "audio_in_", "mixer")
}

fn channel_gains(table: &Table, prefix: &str, module: &str) -> io::Result<HashMap<usize, f32>> {
    let Some(value) = table.get("gains") else {
        return Ok(HashMap::new());
    };
    let gains = value.as_table().ok_or_else(|| invalid_data("gains must be a table"))?;
    gains.keys().map(|port| {
        let Some(channel) = port.strip_prefix(prefix).and_then(channel_number) else {
            return Err(invalid_data(format!("invalid {module} gain jack {port:?}")));
        };
        let gain = number(gains, port)? as f32;
        if !gain.is_finite() {
            return Err(invalid_data(format!("gain for {port:?} must fit in f32")));
        }
        Ok((channel, gain))
    }).collect()
}

fn sequencer_steps(table: &Table) -> io::Result<Vec<Step>> {
    let steps = table.get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid_data("steps must be an array"))?;

    steps.iter().enumerate().map(|(index, step)| {
        let step_table = step.as_table()
            .ok_or_else(|| invalid_data(format!("steps[{index}] must be a table")))?;
        let frequency = read_note(&step_table, "note", "frequency")
            .map_err(|error| invalid_data(format!("steps[{index}]: {error}")))?;
        let gate = number(step_table, "gate")?;
        if !(0.0..=1.0).contains(&gate) {
            return Err(invalid_data(
                format!("steps[{index}].gate must be in 0..=1")
            ));
        }
        let is_enabled = match step_table.get("enabled") {
            Some(value) => value.as_bool()
                .ok_or_else(|| invalid_data(format!("steps[{index}].enabled must be a boolean")))?,
            None => true,
        };
        Ok(Step { frequency, gate, is_enabled })
    }).collect()
}



