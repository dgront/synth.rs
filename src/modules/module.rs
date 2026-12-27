use std::collections::HashMap;
use std::str::FromStr;

use super::Parameter;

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
    /// Per-sample gain multiplier for an oscillator bank channel, numbered from 1.
    ChannelGain(usize),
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
                .map(Self::MixerChannel)
                .or_else(|| port.strip_prefix("gain_").and_then(channel_number).map(Self::ChannelGain))
                .ok_or_else(|| format!("unknown input port {port:?}")),
        }
    }
}

pub(super) fn channel_number(suffix: &str) -> Option<usize> {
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
