use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

use crate::sound::SoundWave;

/// Represents a parameter value that can be set on a module in the synthesizer.
///
/// [`Parameter`]s are received by the `set_parameter()` method of a [`Module`] and allow
/// for real-time control of scalar module parameters (such as gate state or volume value).
/// Vector parameters (like audio buffers) are not sent via messages,
/// but rather through the input/output connections of the modules.
#[derive(Debug, Clone, Copy)]
pub enum Parameter {
    Frequency(f64),
    FrequencyRatio(f64),
    /// Unison detune spread on either side of the base pitch, in semitones.
    Detune(f64),
    /// Number of unison voices.
    Voices(usize),
    Volume(f64),
    Waveform(SoundWave),
    Gate(bool),
    /// Envelope attack duration in seconds.
    Attack(f64),
    /// Envelope decay duration in seconds.
    Decay(f64),
    /// Target level at the end of the extended envelope's decay.
    DecayLevel(f64),
    /// Extended envelope sustain duration in seconds.
    SustainTime(f64),
    /// Target sustain level of an ADSR envelope.
    SustainLevel(f64),
    /// Envelope release duration in seconds. For AD envelopes, this sets the decay duration.
    Release(f64),
    Depth(f64),
    Gain(f64),
    /// Linear gain for a numbered mixer jack, starting at 1.
    ChannelGain(usize, f64),
    Resonance(f64),
    Mix(f64),
    RoomSize(f64),
    Damping(f64),
}

impl Parameter {
    /// Parses a lowercase `snake_case` parameter name and its text value.
    ///
    /// Surrounding whitespace is ignored. Numbers must be finite, gates use `true`
    /// or `false`, and waveforms use lowercase names such as `sine` or `sawtooth`.
    /// Mixer channel gains use names such as `gain_3`.
    /// For example, `parse_pair("depth", "1.5")` yields `Depth(1.5)`.
    ///
    /// # Examples
    /// ```
    /// # use synth::modules::Parameter;
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let param = Parameter::parse_pair("depth", "1.5")?;
    /// assert!(matches!(param, Parameter::Depth(1.5)));
    /// # Ok(())
    /// # }
    /// ```
    pub fn parse_pair(name: &str, value: &str) -> Result<Self, ParameterParseError> {
        let name = name.trim();
        let value = value.trim();
        let invalid_value = |expected| ParameterParseError::InvalidValue {
            name: name.into(),
            value: value.into(),
            expected,
        };
        let number = || {
            value
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())
                .ok_or_else(|| invalid_value("a finite number"))
        };

        Ok(match name {
            "frequency" => Self::Frequency(number()?),
            "frequency_ratio" => Self::FrequencyRatio(number()?),
            "detune" | "detune_fraction" => Self::Detune(number()?),
            "voices" | "n_voices" => Self::Voices(
                value.parse::<usize>().ok().filter(|&count| count > 0)
                    .ok_or_else(|| invalid_value("a positive integer"))?,
            ),
            "volume" => Self::Volume(number()?),
            "waveform" => Self::Waveform(value.parse().map_err(invalid_value)?),
            "gate" => Self::Gate(value.parse().map_err(|_| invalid_value("true or false"))?),
            "attack" | "attack_time" => Self::Attack(number()?),
            "decay" | "decay_time" => Self::Decay(number()?),
            "decay_level" => Self::DecayLevel(number()?),
            "sustain_time" => Self::SustainTime(number()?),
            "sustain_level" => Self::SustainLevel(number()?),
            "release" | "release_time" => Self::Release(number()?),
            "depth" => Self::Depth(number()?),
            "gain" => Self::Gain(number()?),
            "resonance" => Self::Resonance(number()?),
            "mix" => Self::Mix(number()?),
            "room_size" => Self::RoomSize(number()?),
            "damping" => Self::Damping(number()?),
            _ => {
                let channel = name.strip_prefix("gain_").and_then(channel_number)
                    .ok_or_else(|| ParameterParseError::UnknownParameter { name: name.into() })?;
                let gain = number()?;
                if !(gain as f32).is_finite() {
                    return Err(invalid_value("a finite 32-bit gain"));
                }
                Self::ChannelGain(channel, gain)
            }
        })
    }
}

/// Describes why a name and value pair could not be parsed as a parameter.
#[derive(Debug)]
pub enum ParameterParseError {
    /// The name does not identify a parameter.
    UnknownParameter { name: String },
    /// The value did not match the type expected for this parameter.
    InvalidValue {
        name: String,
        value: String,
        expected: &'static str,
    },
}

impl fmt::Display for ParameterParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownParameter { name } => write!(f, "unknown parameter {name:?}"),
            Self::InvalidValue { name, value, expected }
                => write!(f, "invalid value {value:?} for parameter {name:?} (expected {expected})")
        }
    }
}

impl std::error::Error for ParameterParseError {}


/// Represents a message sent to a module in the synthesizer to set a [`Parameter`] value.
///
/// The [`RtMessage`] struct contains the `receiver_module` name of the receiver and the parameter `value`
/// to be set on that module. This allows for real-time control of scalar module parameters
/// (such as gate state or volume value) during audio processing. Once constructed, such a message
/// may be sent by the synthesizer's `send_message` method.
/// Vector parameters (like audio buffers) are not sent via messages, but rather through the input/output connections
/// of the modules.
///
/// # Example
/// ```
/// # use synth::modules::{Parameter, RtMessage};
/// let msg = RtMessage::new("Oscillator1", Parameter::Frequency(440.0));
/// ```
pub struct RtMessage {
    /// The name of the module that should receive this message.
    pub receiver_module: String,
    /// The parameter value to be set on the receiving module.
    ///
    /// This provides both the value and the type of parameter being set, e.g. ``Parameter::Frequency(440.0)`` or ``Parameter::Gate(true)``.
    pub value: Parameter,
}

impl RtMessage {
    /// Creates a new `RtMessage` with the specified receiver module and parameter value.
    pub fn new(receiver_module: impl Into<String>, value: Parameter) -> Self {
        Self { receiver_module: receiver_module.into(), value}
    }
}

/// Represents the various input types that a module can accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    /// Audio samples to process.
    AudioIn,
    /// Reserved port for audio output.
    AudioOut,
    /// Modulation samples for oscillator pitch, filter cutoff, or chorus delay.
    Frequency,
    /// Per-sample multiplier for the module's base gain.
    Gain,
    /// Per-sample filter resonance modulation.
    Resonance,
    /// A mixer audio input jack, numbered from 1.
    MixerChannel(usize),
}

impl FromStr for Input {
    type Err = String;

    /// Parses the name of an input port used in a patch connection.
    fn from_str(port: &str) -> Result<Self, Self::Err> {
        match port {
            "audio_out" => Ok(Self::AudioOut),
            "audio_in" => Ok(Self::AudioIn),
            "frequency" => Ok(Self::Frequency),
            "gain" => Ok(Self::Gain),
            "resonance" => Ok(Self::Resonance),
            _ => port.strip_prefix("audio_in_").and_then(channel_number)
                .map(Self::MixerChannel).ok_or_else(|| format!("unknown input port {port:?}")),
        }
    }
}

fn channel_number(suffix: &str) -> Option<usize> {
    if suffix.starts_with('0') || !suffix.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    suffix.parse().ok()
}

/// Represents a module in the synthesizer.
///
/// Each module takes a set of input buffers and produces an output buffer.
/// Modules can also have parameters that can be set via messages.
pub trait Module {
    /// Sets a parameter value on the module.
    fn set_parameter(&mut self, value: Parameter);
    /// Returns the name of the module.
    fn name(&self) -> &str;
    /// Generates audio samples for the module based on the provided input buffers and writes them to the output buffer.
    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]);
}
