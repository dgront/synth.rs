use std::collections::HashMap;
use std::sync::mpsc::sync_channel;

use synth::modules::{Input, Module, ModuleConfig, Parameter};
use synth::sound::SoundWave;
use synth::Synthesizer;

const BANK: &str = "kind = \"oscillator_bank\"\nname = \"Bank\"\nwaveform = \"sine\"\ngate = true\n";

fn build(settings: &str) -> Box<dyn Module> {
    let (sender, _receiver) = sync_channel(1);
    ModuleConfig::from_toml(&format!("{BANK}{settings}")).unwrap().build(sender).unwrap()
}

#[test]
fn all_three_pitch_configurations_build_the_same_bank() {
    let variants = [
        "frequency = 146.83\nintervals = [0, 7, 15, 22]",
        "note = \"D3\"\nintervals = [0, 7, 15, 22]",
        r#"notes = ["D3", "A3", "F4", "C5"]"#,
    ];
    let output = variants.map(|config| {
        let mut output = [0.0; 128];
        build(config).sample(&HashMap::new(), &mut output);
        output
    });
    assert_eq!(output[0], output[1]);
    assert_eq!(output[1], output[2]);
    let octave = ModuleConfig::from_toml(&format!("{BANK}{}", r#"notes = ["A4", "A5"]"#)).unwrap();
    assert!(matches!(octave, ModuleConfig::OscillatorBank { frequency: 440.0, intervals, .. }
        if intervals == [0.0, 12.0]));
}

#[test]
fn fractional_intervals_and_runtime_tuning_preserve_phase() {
    let mut bank = build("note = \"A4\"\nintervals = [-0.5]\nfrequency_ratio = 12");
    let mut phase = 0.0;
    let mut expected = [0.0; 32];
    let mut output = expected;
    SoundWave::Sine.sample(&mut phase, 880.0 * 2.0_f64.powf(-0.5 / 12.0), &mut expected);
    bank.sample(&HashMap::new(), &mut output);
    assert_eq!(output, expected);

    bank.set_parameter(Parameter::parse_pair("interval_1", "3.5").unwrap());
    bank.set_parameter(Parameter::Frequency(800.0));
    bank.set_parameter(Parameter::FrequencyRatio(-12.0));
    SoundWave::Sine.sample(&mut phase, 400.0 * 2.0_f64.powf(3.5 / 12.0), &mut expected);
    bank.sample(&HashMap::new(), &mut output);
    assert_eq!(output, expected);

    bank.set_parameter(Parameter::Gate(false));
    bank.sample(&HashMap::new(), &mut output);
    assert_eq!(output, [0.0; 32]);
    bank.set_parameter(Parameter::Gate(true));
    SoundWave::Sine.sample(&mut 0.0, 400.0 * 2.0_f64.powf(3.5 / 12.0), &mut expected);
    bank.sample(&HashMap::new(), &mut output);
    assert_eq!(output, expected);
}

#[test]
fn gain_modulation_multiplies_channel_gains_and_keeps_fixed_normalization() {
    let pitch = [0.0, 0.25, 0.5, 0.0];
    let gain = [0.0, 0.25, 1.0, -0.5];
    let mut low = [0.0; 4];
    let mut high = [0.0; 4];
    SoundWave::Sine.sample_modulated(&mut 0.0, 440.0, &pitch, &mut low);
    SoundWave::Sine.sample_modulated(&mut 0.0, 880.0, &pitch, &mut high);

    let mut output = [0.0; 4];
    let pitch_only = HashMap::from([(Input::Frequency, pitch.as_slice())]);
    build("note = \"A4\"\nintervals = [0, 12]").sample(&pitch_only, &mut output);
    assert_eq!(output, std::array::from_fn(|i| (low[i] + high[i]) / 2.0));

    let inputs = HashMap::from([(Input::Frequency, pitch.as_slice()), (Input::ChannelGain(2), gain.as_slice())]);
    let mut bank = build("note = \"A4\"\nintervals = [0, 12]\ngains = { gain_1 = 1.0, gain_2 = 0.25 }");
    bank.sample(&inputs, &mut output);
    assert_eq!(output, std::array::from_fn(|i| (low[i] + high[i] * 0.25 * gain[i]) / 2.0));
    bank.set_parameter(Parameter::ChannelGain(2, 0.0));
    bank.set_parameter(Parameter::Gate(true));
    bank.sample(&inputs, &mut output);
    assert_eq!(output, low.map(|sample| sample / 2.0));
}

#[test]
fn invalid_channels_and_ambiguous_or_empty_pitch_configs_are_rejected() {
    for settings in [
        "note = \"A4\"\nintervals = []",
        "intervals = [0, 12]",
        "notes = []",
        r#"notes = ["A4", "invalid"]"#,
        "notes = [\"A4\"]\nfrequency = 440",
        "note = \"A4\"\nintervals = [0, 12]\ngains = {}",
        "note = \"A4\"\nintervals = [0, 12]\ngains = { gain_1 = 1 }",
        "note = \"A4\"\nintervals = [0, 12]\ngains = { gain_0 = 1, gain_1 = 1 }",
        "note = \"A4\"\nintervals = [0, 12]\ngains = { gain_1 = 1, gain_3 = 1 }",
    ] {
        assert!(ModuleConfig::from_toml(&format!("{BANK}{settings}")).is_err(), "{settings}");
    }
    assert_eq!("gain_2".parse::<Input>().unwrap(), Input::ChannelGain(2));
    assert!("gain_0".parse::<Input>().is_err());
    assert!(Parameter::parse_pair("interval_0", "7").is_err());

    let mut bank = build("note = \"A4\"\nintervals = [0]");
    for channel in [0, 2] {
        bank.set_parameter(Parameter::Interval(channel, 12.0));
        bank.set_parameter(Parameter::ChannelGain(channel, 0.0));
    }
    let mut output = [0.0; 32];
    let mut expected = output;
    SoundWave::Sine.sample(&mut 0.0, 440.0, &mut expected);
    bank.sample(&HashMap::new(), &mut output);
    assert_eq!(output, expected);

    let valid = format!(
        "[[modules]]\n{BANK}notes = [\"A4\"]\n[[connections]]\nmodule = \"Bank\"\noutput = 0\n"
    );
    for port in ["gain_2", "gain"] {
        let patch = format!("{valid}\n[[connections]]\nmodule = \"Bank\"\noutput = 1\ninputs = {{ {port} = 0 }}");
        assert!(Synthesizer::from_toml_str_offline(&patch).is_err());
    }
}

#[test]
fn both_example_patches_render_audio() {
    for patch in [include_str!("../docs/metallic_bank.toml"), include_str!("../docs/harmonic_drone.toml")] {
        let mut synth = Synthesizer::from_toml_str_offline(patch).unwrap();
        let output = synth.render_block(128);
        assert!(output.iter().all(|sample| sample.is_finite()));
        assert!(output.iter().any(|sample| sample.abs() > 0.1));
    }
}
