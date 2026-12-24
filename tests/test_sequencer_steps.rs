use std::collections::HashMap;
use std::sync::mpsc::sync_channel;

use synth::modules::{modules_from_toml_table, EnvelopeMode, Module, ModuleConfig, Parameter, ParameterParseError};
use synth::settings::BUFFER_FRAMES;
use synth::Sequencer;

#[test]
fn quad_has_eight_editable_slots_per_track_with_disabled_slots_kept() {
    let patch = include_str!("../instruments/quad/glass_geometry.toml").parse().unwrap();
    let modules = modules_from_toml_table(&patch).unwrap();
    for (track, count) in [8, 5, 0, 0].into_iter().enumerate() {
        let ModuleConfig::Sequencer { name, steps, .. } = &modules[track] else {
            panic!("expected a sequencer at track {track}");
        };
        assert_eq!(name, &format!("seq-{}", track + 1));
        assert_eq!(steps.len(), 8);
        assert_eq!(steps.iter().filter(|step| step.is_enabled).count(), count);
    }
}

#[test]
fn parses_one_based_step_names_and_keeps_mixer_channels_one_based() {
    assert!(matches!(Parameter::parse_pair("frequency_5", "440"), Ok(Parameter::StepFrequency(4, 440.0))));
    assert!(matches!(Parameter::parse_pair("gate_4", "0.65"), Ok(Parameter::StepGate(3, 0.65))));
    assert!(matches!(Parameter::parse_pair("enable_4", "false"), Ok(Parameter::StepEnabled(3, false))));
    assert!(matches!(Parameter::parse_pair("gain_3", "0.5"), Ok(Parameter::ChannelGain(3, 0.5))));

    for (name, value) in [("frequency_2", "-1"), ("gate_2", "1.1"), ("enable_2", "off")] {
        assert!(matches!(Parameter::parse_pair(name, value), Err(ParameterParseError::InvalidValue { .. })));
    }
    for name in ["frequency_0", "gate_02", "enable_X", "other_2"] {
        assert!(matches!(Parameter::parse_pair(name, "0"), Err(ParameterParseError::UnknownParameter { .. })));
    }
}

#[test]
fn step_edits_preserve_pitch_and_gate_across_disable_and_enable() {
    let (sender, receiver) = sync_channel(16);
    let mut sequencer = Sequencer::new("Track", sender);
    sequencer.connect_frequency("Osc");
    sequencer.connect_gate("Env");
    sequencer.set_steps(vec![(220.0, 0.75), (330.0, 1.0)]);
    let inputs = HashMap::new();
    let mut output = [0.0; 3000]; // Half a step at the default tempo and sample rate.

    for (name, value) in [("enable_1", "false"), ("frequency_1", "440"), ("gate_1", "0.5"), ("enable_3", "true")] {
        sequencer.set_parameter(Parameter::parse_pair(name, value).unwrap());
    }
    sequencer.sample(&inputs, &mut output);
    assert!(matches!(receiver.try_recv().unwrap().value, Parameter::Frequency(330.0)));
    assert!(matches!(receiver.try_recv().unwrap().value, Parameter::Gate(true)));

    sequencer.set_parameter(Parameter::parse_pair("enable_1", "true").unwrap());
    sequencer.set_parameter(Parameter::parse_pair("enable_2", "false").unwrap());
    sequencer.sample(&inputs, &mut output);
    assert!(matches!(receiver.try_recv().unwrap().value, Parameter::Frequency(440.0)));
    assert!(receiver.try_recv().is_err());
    sequencer.sample(&inputs, &mut output);
    assert!(matches!(receiver.try_recv().unwrap().value, Parameter::Gate(false)));

    sequencer.set_parameter(Parameter::parse_pair("gate_1", "0").unwrap());
    sequencer.sample(&inputs, &mut output);
    assert!(receiver.try_recv().is_err());
}

#[test]
fn quad_full_gate_sustains_ar_and_allows_ad_to_decay() {
    let patch = include_str!("../instruments/quad/glass_geometry.toml").parse().unwrap();
    for (track, should_sustain) in [(1, false), (2, true)] {
        let (sender, receiver) = sync_channel(16);
        let mut modules: HashMap<_, _> = modules_from_toml_table(&patch).unwrap().into_iter()
            .map(|config| (config.name().to_owned(), config.build(sender.clone()).unwrap())).collect();
        let sequencer = format!("seq-{track}");
        let envelope = format!("voice-{track}-envelope");
        let inputs = HashMap::new();
        let mut gate = [0.0; BUFFER_FRAMES];
        let mut level = [0.0; BUFFER_FRAMES];
        for index in 1..8 {
            modules.get_mut(&sequencer).unwrap().set_parameter(Parameter::StepEnabled(index, false));
        }

        for block in 0..96 {
            let sequencer = modules.get_mut(&sequencer).unwrap();
            if block == 0 { sequencer.set_parameter(Parameter::StepGate(0, 0.75)); }
            if block == 24 { sequencer.set_parameter(Parameter::StepGate(0, 1.0)); }
            sequencer.sample(&inputs, &mut gate);
            while let Ok(message) = receiver.try_recv() {
                modules.get_mut(&message.receiver_module).unwrap().set_parameter(message.value);
            }
            modules.get_mut(&envelope).unwrap().sample(&inputs, &mut level);
        }

        assert!(level.iter().all(|&sample| sample == if should_sustain { 1.0 } else { 0.0 }));
        if !should_sustain {
            let envelope = modules.get_mut(&envelope).unwrap();
            envelope.set_parameter(Parameter::EnvelopeMode(EnvelopeMode::AR));
            for _ in 0..4 {
                envelope.sample(&inputs, &mut level);
            }
            assert!(level.iter().all(|&sample| sample == 1.0));
        }
    }
}
