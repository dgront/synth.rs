//! This module implements the web interface for the Quad synthesizer.
//!

use std::{collections::HashMap, fs, io};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use askama::Template;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::Json;
use axum::response::{Html, Redirect};
use serde::{Deserialize, Serialize};
use synth::modules::{modules_from_toml_table, EnvelopeMode, FilterMode, ModuleConfig, Parameter, RtMessage};
use synth::Synthesizer;
use toml::{Table, Value};

use crate::{start_audio, AudioPlayback};

#[derive(Template)]
#[template(path = "quad/gui/index.html")]
pub(super) struct QuadPage<'a> {
    pub presets: &'a [Preset],
    pub selected: usize,
    pub settings: &'a [PanelSetting],
    pub paused: bool,
}

pub(super) struct Preset {
    filename: String,
    path: PathBuf,
}

pub(super) struct PanelSetting {
    id: String,
    value: String,
}

pub(super) struct QuadState {
    presets: Vec<Preset>,
    active: Mutex<ActivePreset>,
}

struct ActivePreset {
    selected: usize,
    settings: Vec<PanelSetting>,
    audio: Option<AudioPlayback>,
}

impl QuadState {
    pub(super) fn new(directory: &Path) -> io::Result<Self> {
        let presets = list_presets(directory)?;
        let selected = presets.iter().position(|preset| preset.filename == "glass_geometry.toml").unwrap_or(0);
        let (source, settings) = presets[selected].read()?;
        let audio = start_audio(source)?;
        Ok(Self { presets, active: Mutex::new(ActivePreset { selected, settings, audio: Some(audio) }) })
    }

    fn select(&self, selected: usize) -> io::Result<()> {
        let (source, settings) = self.presets[selected].read()?;
        // Check the graph before stopping the current patch or touching its audio device.
        Synthesizer::from_toml_str_offline(&source).map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, error.to_string())
        })?;

        let mut active = self.active.lock().map_err(|_| io::Error::other("Preset state unavailable"))?;
        if let Some(audio) = active.audio.take() {
            audio.stop()?;
        }
        active.audio = Some(start_audio(source)?);
        active.selected = selected;
        active.settings = settings;
        Ok(())
    }
}

pub(super) fn list_presets(directory: &Path) -> io::Result<Vec<Preset>> {
    let mut presets = Vec::new();
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("toml") || !path.is_file() { continue; }
        let filename = path.file_name().unwrap().to_string_lossy().into_owned();
        presets.push(Preset { filename, path });
    }
    if presets.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("No TOML presets in {}", directory.display())));
    }
    presets.sort_by(|left, right| left.filename.cmp(&right.filename));
    Ok(presets)
}

impl Preset {
    fn read(&self) -> io::Result<(String, Vec<PanelSetting>)> {
        let source = fs::read_to_string(&self.path)?;
        let settings = panel_settings(&source)?;
        Ok((source, settings))
    }
}

/// Resolves patch values to the fixed QUAD control IDs.
pub(super) fn panel_settings(source: &str) -> io::Result<Vec<PanelSetting>> {
    let patch = source.parse::<Table>().map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let modules = modules_from_toml_table(&patch)?;
    let sections = patch["modules"].as_array().unwrap();
    let mut settings = Vec::new();
    for (module, section) in modules.iter().zip(sections) {
        let name = module.name();
        let mut add = |suffix: &str, value: String| settings.push(PanelSetting { id: format!("{name}-{suffix}"), value });
        match module {
            ModuleConfig::Sequencer { bpm, steps_per_beat, steps, .. } => {
                let track = name.strip_prefix("seq-").and_then(|index| voice_index::<4>(index).ok());
                let Some(track) = track else { continue; };
                let octave = section.get("octave").and_then(Value::as_integer).filter(|n| (0..=8).contains(n))
                    .unwrap_or([4, 3, 2, 4][track - 1]);
                let active_steps = steps.iter().take(8).filter(|step| step.is_enabled).count();
                add("octave", octave.to_string());
                add("bpm", bpm.to_string());
                add("beats", active_steps.div_ceil(*steps_per_beat).max(1).to_string());
                for index in 0..8 {
                    let step = steps.get(index);
                    let center = 12 * octave + 9;
                    let pitch = step.filter(|step| step.frequency > 0.0).map_or(center, |step| {
                        (57.0 + 12.0 * (step.frequency / 440.0).log2()).round().clamp(0.0, 107.0) as i64
                    });
                    let gate = step.filter(|step| step.is_enabled).map_or(-0.05, |step| step.gate);
                    add(&format!("step-{}-pitch", index + 1), (pitch - center).to_string());
                    add(&format!("step-{}-gate", index + 1), gate.to_string());
                }
            }
            ModuleConfig::UnisonOscillator { n_voices, detune_fraction, waveform, gate, .. } => {
                add("voices", n_voices.to_string());
                add("detune", detune_fraction.to_string());
                add("waveform", format!("{waveform:?}").to_ascii_lowercase());
                add("gate", gate.to_string());
            }
            ModuleConfig::Oscillator { frequency_ratio, waveform, gate, .. } => {
                add("tune", frequency_ratio.to_string());
                add("voices", "1".into());
                add("detune", "0".into());
                add("waveform", format!("{waveform:?}").to_ascii_lowercase());
                add("gate", gate.to_string());
            }
            ModuleConfig::LFO { frequency, depth, .. } => {
                add("rate", frequency.to_string());
                add("depth", depth.to_string());
            }
            ModuleConfig::BiquadFilter { mode, cutoff, resonance, depth, .. } => {
                let value = match mode {
                    FilterMode::LowPass => "lowpass",
                    FilterMode::HighPass => "highpass",
                    FilterMode::BandPass => "bandpass",
                };
                add("type", value.into());
                add("cutoff", cutoff.to_string());
                add("resonance", resonance.to_string());
                add("env", depth.to_string());
            }
            ModuleConfig::Envelope { mode, attack_time, decay_time, release_time, .. } => {
                let (choice, tail) = match mode {
                    EnvelopeMode::AD => ("ad", decay_time),
                    EnvelopeMode::AR => ("ar", release_time),
                    _ => continue,
                };
                add("mode", choice.into());
                add("attack", attack_time.to_string());
                add("decay-release", tail.to_string());
            }
            ModuleConfig::Mixer { gains, .. } if name == "mixer" => {
                for channel in 1..=4 {
                    add(&format!("channel-{channel}"), gains.get(&channel).copied().unwrap_or(1.0).to_string());
                }
            }
            ModuleConfig::Chorus { frequency, depth, mix, .. } => {
                add("rate", frequency.to_string());
                add("depth", depth.to_string());
                add("mix", mix.to_string());
            }
            ModuleConfig::Freeverb { room_size, damping, mix, .. } => {
                add("room", room_size.to_string());
                add("damping", damping.to_string());
                add("mix", mix.to_string());
            }
            ModuleConfig::VCA { gain, .. } if name == "master" => add("volume", gain.to_string()),
            _ => {}
        }
    }
    Ok(settings)
}

/// Represents a control message received from the Quad web interface
#[derive(Deserialize)]
pub(super) struct ControlMessage {
    pub(super) id: String,
    pub(super) value: ControlValue,
}

/// Represents a control value received from the Quad web interface.
///
/// This enum stores the value received from a control message along with its type (number, boolean, or text).
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ControlValue {
    Number(f64),
    Boolean(bool),
    Text(String),
}

impl ControlValue {
    /// Converts the control value to a `f64` number, ensuring it falls within the specified range.
    fn number(self, range: RangeInclusive<f64>) -> Result<f64, StatusCode> {
        match self {
            Self::Number(value) if range.contains(&value) => Ok(value),
            _ => Err(StatusCode::BAD_REQUEST),
        }
    }

    /// Converts the control value to a `usize` number, ensuring it falls within the specified range.
    fn integer(self, range: RangeInclusive<f64>) -> Result<usize, StatusCode> {
        let value = self.number(range)?;
        if value.fract() == 0.0 { Ok(value as usize) } else { Err(StatusCode::BAD_REQUEST) }
    }
}

pub(super) async fn quad_control(
    State(state): State<Arc<QuadState>>, Json(message): Json<ControlMessage>,
) -> Result<StatusCode, StatusCode> {
    let active = state.active.try_lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let audio = active.audio.as_ref().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    playback_control(audio, message)
}

#[derive(Default, Serialize)]
struct ActivitySnapshot {
    sequencers: HashMap<String, SequencerSnapshot>,
    mixers: HashMap<String, HashMap<usize, f32>>,
}

#[derive(Serialize)]
struct SequencerSnapshot {
    step: Option<usize>,
    gate: bool,
}

/// Serves the current sequencer steps and post-gain mixer peaks.
pub(super) async fn quad_activity(
    State(state): State<Arc<QuadState>>,
) -> Result<impl axum::response::IntoResponse, StatusCode> {
    let active = state.active.try_lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut snapshot = ActivitySnapshot::default();
    if let Some(audio) = &active.audio {
        let playing = audio.is_playing();
        for (name, activity) in &audio.activity.sequencers {
            let state = if playing { activity.read() } else { None };
            let (step, gate) = state.map_or((None, false), |(step, gate)| (Some(step), gate));
            snapshot.sequencers.insert(name.clone(), SequencerSnapshot { step, gate });
        }
        for (name, activity) in &audio.activity.mixers {
            let levels = activity.levels().map(|(channel, level)| (channel, if playing { level } else { 0.0 }));
            snapshot.mixers.insert(name.clone(), levels.collect());
        }
    }
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(snapshot)))
}

pub(super) fn playback_control(audio: &AudioPlayback, message: ControlMessage) -> Result<StatusCode, StatusCode> {
    match message.id.as_str() {
        "transport-play" | "transport-pause" => {
            if !matches!(message.value, ControlValue::Boolean(true)) { return Err(StatusCode::BAD_REQUEST); }
            audio.set_paused(message.id == "transport-pause");
            Ok(StatusCode::NO_CONTENT)
        }
        _ => send_control(&audio.sender, message),
    }
}

pub(super) fn send_control(audio: &SyncSender<RtMessage>, message: ControlMessage) -> Result<StatusCode, StatusCode> {
    let message = quad_rt_message(message)?;
    audio.try_send(message).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    Ok(StatusCode::NO_CONTENT)
}

pub(super) fn quad_rt_message(message: ControlMessage) -> Result<RtMessage, StatusCode> {
    use Parameter::*;

    let ControlMessage { id, value } = message;
    if let Some(voice) = id.strip_prefix("voice-") {
        return voice_message(voice, value);
    }
    if let Some(step) = id.strip_prefix("seq-") {
        return sequencer_message(step, value);
    }
    if let Some(channel) = id.strip_prefix("mixer-channel-") {
        let channel = voice_index::<4>(channel)?;
        return Ok(RtMessage::new("mixer", ChannelGain(channel, value.number(0.0..=1.0)?)));
    }

    let (module, parameter) = match id.as_str() {
        "master-volume" => ("master", Gain(value.number(0.0..=1.0)?)),
        "chorus-rate" => ("chorus", Frequency(value.number(0.01..=5.0)?)),
        "chorus-depth" => ("chorus", Depth(value.number(0.0..=1.0)?)),
        "chorus-mix" => ("chorus", Mix(value.number(0.0..=1.0)?)),
        "reverb-room" => ("reverb", RoomSize(value.number(0.0..=1.0)?)),
        "reverb-damping" => ("reverb", Damping(value.number(0.0..=1.0)?)),
        "reverb-mix" => ("reverb", Mix(value.number(0.0..=1.0)?)),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(RtMessage::new(module, parameter))
}

pub(super) fn voice_message(id: &str, value: ControlValue) -> Result<RtMessage, StatusCode> {
    use Parameter::*;

    let (index, control) = id.split_once('-').ok_or(StatusCode::NOT_FOUND)?;
    let voice = voice_index::<4>(index)?;
    let (section, parameter) = match control {
        "osc-voices" => ("osc", Voices(value.integer(1.0..=8.0)?)),
        "osc-detune" => ("osc", Detune(value.number(0.0..=2.0)?)),
        "osc-gate" => match value {
            ControlValue::Boolean(open) => ("osc", Gate(open)),
            _ => return Err(StatusCode::BAD_REQUEST),
        },
        "osc-waveform" => match value {
            ControlValue::Text(waveform) => ("osc", Waveform(waveform.parse().map_err(|_| StatusCode::BAD_REQUEST)?)),
            _ => return Err(StatusCode::BAD_REQUEST),
        },
        "lfo-rate" => ("lfo", Frequency(value.number(0.01..=5.0)?)),
        "lfo-depth" => ("lfo", Depth(value.number(0.0..=0.1)?)),
        "filter-type" => match value {
            ControlValue::Text(mode) => ("filter", Parameter::parse_pair("filter_mode", &mode)
                .map_err(|_| StatusCode::BAD_REQUEST)?),
            _ => return Err(StatusCode::BAD_REQUEST),
        },
        "filter-cutoff" => ("filter", Frequency(value.number(20.0..=8000.0)?)),
        "filter-resonance" => ("filter", Resonance(value.number(0.1..=10.0)?)),
        "filter-env" => ("filter", Depth(value.number(0.0..=4.0)?)),
        "envelope-attack" => ("envelope", Attack(value.number(0.0..=1.0)?)),
        "envelope-mode" => match value {
            ControlValue::Text(mode) => ("envelope", Parameter::parse_pair("envelope_mode", &mode)
                .map_err(|_| StatusCode::BAD_REQUEST)?),
            _ => return Err(StatusCode::BAD_REQUEST),
        },
        // AD envelopes already treat Release as their one-shot decay time.
        "envelope-decay-release" => ("envelope", Release(value.number(0.0..=2.0)?)),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(RtMessage::new(format!("voice-{voice}-{section}"), parameter))
}

/// Extracts an integer (the voice index) from a string and returns it as a `usize` if found
///
/// Otherwise, results in `Err(StatusCode::NOT_FOUND)`.
///
fn voice_index<const N: usize>(index: &str) -> Result<usize, StatusCode> {
    match index.as_bytes() {
        [digit @ b'1'..=b'9'] if usize::from(digit - b'0') <= N => Ok(usize::from(digit - b'0')),
        _ => Err(StatusCode::NOT_FOUND),
    }
}

fn sequencer_message(id: &str, value: ControlValue) -> Result<RtMessage, StatusCode> {
    let (track, control) = id.split_once('-').ok_or(StatusCode::NOT_FOUND)?;
    let track = voice_index::<4>(track)?;
    let target = format!("seq-{track}");
    if control == "bpm" {
        return Ok(RtMessage::new(target, Parameter::Bpm(value.number(10.0..=300.0)?)));
    }

    let step = control.strip_prefix("step-").ok_or(StatusCode::NOT_FOUND)?;
    let (index, control) = step.split_once('-').ok_or(StatusCode::NOT_FOUND)?;
    let index = voice_index::<8>(index)? - 1;
    let parameter = match control {
        "pitch" => Parameter::StepFrequency(index, value.number(0.0..=8000.0)?),
        "gate" => Parameter::StepGate(index, value.number(0.0..=1.0)?),
        "enable" => match value {
            ControlValue::Boolean(enabled) => Parameter::StepEnabled(index, enabled),
            _ => return Err(StatusCode::BAD_REQUEST),
        },
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(RtMessage::new(target, parameter))
}

/// Serves the panel with the selected preset's initial settings.
pub(super) async fn quad_index_html(
    State(state): State<Arc<QuadState>>,
) -> Result<impl axum::response::IntoResponse, StatusCode> {
    let active = state.active.try_lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let paused = active.audio.as_ref().map(AudioPlayback::is_paused).unwrap_or(true);
    let page = QuadPage { presets: &state.presets, selected: active.selected, settings: &active.settings, paused };
    let html = page.render().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Html(html)))
}

/// Restarts audio with a preset from the startup list and reloads the panel.
pub(super) async fn quad_load_preset(
    State(state): State<Arc<QuadState>>, body: String,
) -> Result<Redirect, (StatusCode, String)> {
    // The form submits only a numeric index, so no filename decoding is needed.
    let selected = body.strip_prefix("preset=").and_then(|value| value.parse::<usize>().ok())
        .filter(|&index| index < state.presets.len())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, "Unknown QUAD preset".into()))?;

    tokio::task::spawn_blocking(move || state.select(selected)).await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
        .map_err(|error| {
            let status = if error.kind() == io::ErrorKind::InvalidData {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::SERVICE_UNAVAILABLE
            };
            (status, error.to_string())
        })?;
    Ok(Redirect::to("/"))
}

/// Serves the CSS stylesheet for the Quad synthesizer interface.
pub(super) async fn quad_stylesheet() -> impl axum::response::IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../../instruments/quad/gui/style.css"),
    )
}

/// Serves the JavaScript for the Quad synthesizer interface.
pub(super) async fn quad_script() -> impl axum::response::IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
        include_str!("../../instruments/quad/gui/quad.js"),
    )
}
