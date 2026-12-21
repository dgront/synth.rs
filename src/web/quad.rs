use std::ops::RangeInclusive;

use axum::http::StatusCode;
use serde::Deserialize;
use synth::modules::{Parameter, RtMessage};

#[derive(Deserialize)]
pub(super) struct ControlMessage {
    pub(super) id: String,
    pub(super) value: ControlValue,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum ControlValue {
    Number(f64),
    Boolean(bool),
    Text(String),
}

impl ControlValue {
    fn number(self, range: RangeInclusive<f64>) -> Result<f64, StatusCode> {
        match self {
            Self::Number(value) if range.contains(&value) => Ok(value),
            _ => Err(StatusCode::BAD_REQUEST),
        }
    }

    fn integer(self, range: RangeInclusive<f64>) -> Result<usize, StatusCode> {
        let value = self.number(range)?;
        if value.fract() == 0.0 { Ok(value as usize) } else { Err(StatusCode::BAD_REQUEST) }
    }
}

pub(super) fn quad_rt_message(message: ControlMessage) -> Result<RtMessage, StatusCode> {
    use Parameter::*;

    let ControlMessage { id, value } = message;
    if let Some(voice) = id.strip_prefix("voice-") {
        return voice_message(voice, value);
    }
    if let Some(channel) = id.strip_prefix("mixer-channel-") {
        let channel = quad_index(channel)?;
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

fn voice_message(id: &str, value: ControlValue) -> Result<RtMessage, StatusCode> {
    use Parameter::*;

    let (index, control) = id.split_once('-').ok_or(StatusCode::NOT_FOUND)?;
    let voice = quad_index(index)?;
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
        // AD envelopes already treat Release as their one-shot decay time.
        "envelope-decay-release" => ("envelope", Release(value.number(0.0..=2.0)?)),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(RtMessage::new(format!("voice-{voice}-{section}"), parameter))
}

fn quad_index(index: &str) -> Result<usize, StatusCode> {
    match index.as_bytes() {
        [digit @ b'1'..=b'4'] => Ok(usize::from(digit - b'0')),
        _ => Err(StatusCode::NOT_FOUND),
    }
}
