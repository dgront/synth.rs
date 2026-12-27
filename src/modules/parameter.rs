use std::fmt;

use super::noise::{DENSITY_RANGE, RATE_RANGE};
use super::{module::channel_number, DistortionMode, EnvelopeMode, FilterMode, NoiseColor};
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
    /// Selects the spectral shape of a noise source.
    NoiseColor(NoiseColor),
    /// Number of random noise updates per second.
    Rate(f64),
    /// Probability of producing a nonzero noise value at each update.
    Density(f64),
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
    /// Switches the envelope to the selected mode.
    EnvelopeMode(EnvelopeMode),
    Depth(f64),
    Gain(f64),
    /// Linear gain for a numbered mixer or oscillator bank channel, starting at 1.
    ChannelGain(usize, f64),
    /// Semitone offset for an oscillator bank channel, numbered from 1.
    Interval(usize, f64),
    Resonance(f64),
    /// Selects the response of a biquad filter.
    FilterMode(FilterMode),
    Mix(f64),
    /// Input gain applied before distortion.
    Drive(f64),
    /// Selects the distortion algorithm.
    DistortionMode(DistortionMode),
    RoomSize(f64),
    Damping(f64),
    Bpm(f64),
    StepsPerBeat(usize),
    /// Frequency in hertz for a sequencer step, indexed from zero.
    StepFrequency(usize, f64),
    /// Gate fraction for a sequencer step, indexed from zero.
    StepGate(usize, f64),
    /// Whether a sequencer step is played, indexed from zero.
    StepEnabled(usize, bool),
}

impl Parameter {
    /// Parses a lowercase `snake_case` parameter name and its text value.
    ///
    /// Surrounding whitespace is ignored. Numbers must be finite. Plain `gate` and
    /// step enable values use `true` or `false`. Waveform names use lowercase.
    /// Mixer channels and sequencer steps use one-based names such as `gain_3`,
    /// `frequency_4`, `gate_4`, and `enable_4`. Step gate values range from 0 to 1.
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

        let integer = || {
            value
                .parse::<usize>()
                .ok()
                .ok_or_else(|| invalid_value("a positive integer"))
        };
        let boolean = || value.parse::<bool>().map_err(|_| invalid_value("true or false"));

        Ok(match name {
            "frequency" => Self::Frequency(number()?),
            "frequency_ratio" => Self::FrequencyRatio(number()?),
            "detune" | "detune_fraction" => Self::Detune(number()?),
            "voices" | "n_voices" => Self::Voices(integer()?),
            "volume" => Self::Volume(number()?),
            "waveform" => Self::Waveform(value.parse().map_err(invalid_value)?),
            "noise_color" => Self::NoiseColor(value.parse().map_err(invalid_value)?),
            "rate" => {
                let rate = number()?;
                if !RATE_RANGE.contains(&rate) { return Err(invalid_value("an update rate from 0.1 Hz to the sample rate")); }
                Self::Rate(rate)
            }
            "density" => {
                let density = number()?;
                if !DENSITY_RANGE.contains(&density) { return Err(invalid_value("a probability in 0..=1")); }
                Self::Density(density)
            }
            "gate" => Self::Gate(boolean()?),
            "attack" | "attack_time" => Self::Attack(number()?),
            "decay" | "decay_time" => Self::Decay(number()?),
            "decay_level" => Self::DecayLevel(number()?),
            "sustain_time" => Self::SustainTime(number()?),
            "sustain_level" => Self::SustainLevel(number()?),
            "release" | "release_time" => Self::Release(number()?),
            "envelope_mode" => Self::EnvelopeMode(value.parse().map_err(invalid_value)?),
            "depth" => Self::Depth(number()?),
            "gain" => Self::Gain(number()?),
            "resonance" => Self::Resonance(number()?),
            "filter_mode" => Self::FilterMode(value.parse().map_err(invalid_value)?),
            "mix" => Self::Mix(number()?),
            "drive" => Self::Drive(number()?),
            "distortion_mode" => Self::DistortionMode(value.parse().map_err(invalid_value)?),
            "room_size" => Self::RoomSize(number()?),
            "damping" => Self::Damping(number()?),
            "bpm" => Self::Bpm(number()?),
            "steps_per_beat" => Self::StepsPerBeat(integer()?),
            _ => {
                let unknown = || ParameterParseError::UnknownParameter { name: name.into() };
                let (kind, suffix) = name.rsplit_once('_').ok_or_else(unknown)?;
                let index = channel_number(suffix).ok_or_else(unknown)?;
                match kind {
                    "gain" => {
                        let gain = number()?;
                        if !(gain as f32).is_finite() { return Err(invalid_value("a finite 32-bit gain")); }
                        Self::ChannelGain(index, gain)
                    }
                    "interval" => Self::Interval(index, number()?),
                    "frequency" => {
                        let frequency = number()?;
                        if frequency < 0.0 {
                            return Err(invalid_value("a nonnegative frequency in Hz"));
                        }
                        Self::StepFrequency(index - 1, frequency)
                    }
                    "gate" => {
                        let gate = number()?;
                        if !(0.0..=1.0).contains(&gate) {
                            return Err(invalid_value("a gate fraction in 0..=1"));
                        }
                        Self::StepGate(index - 1, gate)
                    }
                    "enable" => Self::StepEnabled(index - 1, boolean()?),
                    _ => return Err(unknown()),
                }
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
