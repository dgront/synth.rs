//! This module implements the web interface for the Quad synthesizer.
//!

use std::ops::RangeInclusive;
use std::sync::mpsc::SyncSender;
use askama::Template;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::Json;
use axum::response::Html;
use serde::Deserialize;
use synth::modules::{Parameter, RtMessage};

#[derive(Template)]
#[template(path = "quad/gui/index.html")]
struct QuadPage;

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

pub(super) async fn quad_control(State(audio): State<SyncSender<RtMessage>>, Json(message): Json<ControlMessage>) -> Result<StatusCode, StatusCode> {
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
        "lfo-depth" => ("lfo", Depth(value.number(0.0..=1.0)?)),
        "filter-cutoff" => ("filter", Frequency(value.number(20.0..=8000.0)?)),
        "filter-resonance" => ("filter", Resonance(value.number(0.1..=10.0)?)),
        "filter-env" => ("filter", Depth(value.number(0.0..=4.0)?)),
        "envelope-attack" => ("envelope", Attack(value.number(0.0..=2.0)?)),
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
        return Ok(RtMessage::new(target, Parameter::Bpm(value.number(20.0..=300.0)?)));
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

/// Serves the HTML page for the Quad synthesizer interface.
pub(super) async fn quad_index_html() -> Result<Html<String>, StatusCode> {
    let page = QuadPage.render().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Html(page))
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
