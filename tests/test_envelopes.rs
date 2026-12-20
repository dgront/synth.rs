use std::collections::HashMap;

use synth::modules::{ADEnvelope, ADSREnvelope, AREnvelope, Module, ModuleConfig, Parameter};
use synth::settings::DT;

fn render<const N: usize>(envelope: &mut dyn Module) -> [f32; N] {
    let mut output = [0.0; N];
    envelope.sample(&HashMap::new(), &mut output);
    output
}

#[test]
fn ad_finishes_its_decay_after_gate_off() {
    let mut envelope = ADEnvelope::new("AD", 2.0 * DT, 2.0 * DT);
    assert_eq!(render::<2>(&mut envelope), [0.0; 2]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut envelope), [0.5]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<4>(&mut envelope), [1.0, 0.5, 0.0, 0.0]);
}

#[test]
fn ar_can_release_during_attack_or_hold_at_the_peak() {
    let mut envelope = AREnvelope::new("AR", 4.0 * DT, 2.0 * DT);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut envelope), [0.25]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.125, 0.0, 0.0]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<6>(&mut envelope), [0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.5, 0.0, 0.0]);

    let mut instant = AREnvelope::new("Instant", 0.0, 0.0);
    instant.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut instant), [1.0]);
    instant.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<1>(&mut instant), [0.0]);
}

#[test]
fn adsr_holds_its_sustain_level_until_gate_off() {
    let mut envelope = ADSREnvelope::new("ADSR", 2.0 * DT, 2.0 * DT, 0.25, 2.0 * DT);
    assert_eq!(render::<2>(&mut envelope), [0.0; 2]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<4>(&mut envelope), [0.5, 1.0, 0.625, 0.25]);
    assert_eq!(render::<256>(&mut envelope), [0.25; 256]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.125, 0.0, 0.0]);
}

#[test]
fn toml_accepts_classical_and_extended_envelope_kinds() {
    let build_config = |kind, fields| {
        ModuleConfig::from_toml(&format!("kind = \"{kind}\"\nname = \"Env\"\nattack_time = 0.01\n{fields}"))
            .unwrap()
    };
    let ad = build_config("ad_envelope", "decay_time = 0.1");
    let ar = build_config("ar_envelope", "release_time = 0.2");
    let adsr = build_config("adsr_envelope", "decay_time = 0.1\nsustain_level = 0.5\nrelease_time = 0.2");
    assert!(matches!(ad, ModuleConfig::ADEnvelope { .. }));
    assert!(matches!(ar, ModuleConfig::AREnvelope { .. }));
    assert!(matches!(adsr, ModuleConfig::ADSREnvelope { .. }));
    for config in [ad, ar, adsr] {
        assert_eq!(config.build().unwrap().name(), "Env");
    }

    let extended_fields = "decay_time = 0.1\ndecay_level = 0.8\nsustain_time = 1.0\n\
                          sustain_level = 0.5\nrelease_time = 0.2";
    for kind in ["adsr_envelope", "extended_adsr_envelope"] {
        let config = build_config(kind, extended_fields);
        assert!(matches!(config, ModuleConfig::ExtendedADSREnvelope { .. }));
    }
}
