

#[cfg(test)]
mod tests {
    use synth::modules::{Parameter, ParameterParseError};
    use synth::sound::SoundWave;

    #[test]
    fn parse_pair_accepts_numeric_gate_and_waveform_values() {
        assert!(matches!(
            Parameter::parse_pair(" depth ", " 1.5 "),
            Ok(Parameter::Depth(1.5))
        ));
        assert!(matches!(
            Parameter::parse_pair("gate", "false"),
            Ok(Parameter::Gate(false))
        ));
        assert!(matches!(
            Parameter::parse_pair("waveform", "sawtooth"),
            Ok(Parameter::Waveform(SoundWave::Sawtooth))
        ));
    }

    #[test]
    fn parse_pair_rejects_non_finite_numbers() {
        for value in ["NaN", "inf", "-inf", "1e999"] {
            assert!(matches!(
            Parameter::parse_pair("depth", value),
            Err(ParameterParseError::InvalidValue {
                expected: "a finite number",
                ..
            })
        ));
        }
    }

    #[test]
    fn parse_pair_distinguishes_unknown_names_from_invalid_values() {
        assert!(matches!(
            Parameter::parse_pair("amplitude", "1.5"),
            Err(ParameterParseError::UnknownParameter { .. })
        ));
        for (name, value) in [("depth", "high"), ("gate", "on"), ("waveform", "noise")] {
            assert!(matches!(
                Parameter::parse_pair(name, value),
                Err(ParameterParseError::InvalidValue { .. })
            ));
        }
    }
}

