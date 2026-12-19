use std::collections::HashMap;

use synth::modules::{calculate_frequency, Input, Module, ModuleConfig, Parameter, UnisonOscillator};
use synth::settings::BUFFER_FRAMES;
use synth::sound::SoundWave;

#[test]
fn averages_both_detuned_voices_across_blocks() {
    let mut unison = UnisonOscillator::from_attrs("Unison", 2, 0.5);
    unison.set_gate(true);

    let low_frequency = calculate_frequency(440.0, 1.0, -0.5);
    let high_frequency = calculate_frequency(440.0, 1.0, 0.5);
    let mut low_phase = 0.0;
    let mut high_phase = 0.0;
    for modulated in [false, true] {
        let mut low = [0.0; BUFFER_FRAMES];
        let mut high = [0.0; BUFFER_FRAMES];
        let mut output = [0.0; BUFFER_FRAMES];

        if modulated {
            let mut modulation = [0.0; BUFFER_FRAMES];
            modulation[BUFFER_FRAMES / 2..].fill(0.5);
            SoundWave::Sine.sample_modulated(&mut low_phase, low_frequency, &modulation, &mut low);
            SoundWave::Sine.sample_modulated(&mut high_phase, high_frequency, &modulation, &mut high);
            unison.sample(&HashMap::from([(Input::Frequency, modulation.as_slice())]), &mut output);
        } else {
            SoundWave::Sine.sample(&mut low_phase, low_frequency, &mut low);
            SoundWave::Sine.sample(&mut high_phase, high_frequency, &mut high);
            unison.sample(&HashMap::new(), &mut output);
        }

        for ((actual, low), high) in output.into_iter().zip(low).zip(high) {
            assert!((actual - (low + high) / 2.0).abs() < 1e-6);
        }
    }
}

#[test]
fn detune_changes_keep_phase_and_use_the_base_frequency() {
    let mut unison = UnisonOscillator::from_attrs("Unison", 2, 0.0);
    unison.set_parameter(Parameter::Frequency(550.0));
    unison.set_gate(true);

    let mut output = [0.0; 32];
    let mut expected = [0.0; 32];
    let mut low_phase = 0.0;
    SoundWave::Sine.sample(&mut low_phase, 550.0, &mut expected);
    let mut high_phase = low_phase;
    let inputs = HashMap::new();
    unison.sample(&inputs, &mut output);
    assert_eq!(output, expected);

    let low_frequency = calculate_frequency(550.0, 1.0, -0.5);
    let high_frequency = calculate_frequency(550.0, 1.0, 0.5);
    for _ in 0..2 {
        unison.set_parameter(Parameter::Detune(0.5));
        unison.sample(&inputs, &mut output);

        let mut high = [0.0; 32];
        SoundWave::Sine.sample(&mut low_phase, low_frequency, &mut expected);
        SoundWave::Sine.sample(&mut high_phase, high_frequency, &mut high);
        assert_eq!(output, std::array::from_fn(|index| (expected[index] + high[index]) / 2.0));
    }
}

#[test]
fn voice_count_changes_keep_live_settings_and_retune_surviving_voices() {
    let mut unison = ModuleConfig::from_toml(
        r#"
        kind = "unison_oscillator"
        name = "Unison"
        n_voices = 1
        detune_fraction = 12.0
        bandlimited = false
        "#,
    )
    .unwrap()
    .build()
    .unwrap();
    unison.set_parameter(Parameter::Frequency(660.0));
    unison.set_parameter(Parameter::Waveform(SoundWave::Triangle));
    unison.set_parameter(Parameter::Gate(true));

    let inputs = HashMap::new();
    let mut output = [0.0; 32];
    let mut low = [0.0; 32];
    let mut low_phase = 0.0;
    unison.sample(&inputs, &mut output);
    SoundWave::Triangle.sample(&mut low_phase, 660.0, &mut low);
    assert_eq!(output, low);

    unison.set_parameter(Parameter::Voices(2));
    unison.sample(&inputs, &mut output);
    let mut high = [0.0; 32];
    let mut high_phase = 0.0;
    SoundWave::Triangle.sample(&mut low_phase, 330.0, &mut low);
    SoundWave::Triangle.sample(&mut high_phase, 1320.0, &mut high);
    assert_eq!(output, std::array::from_fn(|index| (low[index] + high[index]) / 2.0));

    unison.set_parameter(Parameter::Voices(1));
    unison.set_parameter(Parameter::Voices(0));
    unison.sample(&inputs, &mut output);
    SoundWave::Triangle.sample(&mut low_phase, 660.0, &mut low);
    assert_eq!(output, low);
}
