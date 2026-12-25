use std::collections::HashMap;
use std::sync::mpsc::sync_channel;

use synth::modules::{Envelope, EnvelopeMode, Module, ModuleConfig, Parameter};
use synth::settings::DT;

fn render<const N: usize>(envelope: &mut dyn Module) -> [f32; N] {
    let mut output = [0.0; N];
    envelope.sample(&HashMap::new(), &mut output);
    output
}

#[test]
fn ad_finishes_its_decay_after_gate_off() {
    let mut envelope = Envelope::ad("AD", 2.0 * DT, 2.0 * DT);
    assert_eq!(render::<2>(&mut envelope), [0.0; 2]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut envelope), [0.5]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<4>(&mut envelope), [1.0, 0.5, 0.0, 0.0]);
}

#[test]
fn ar_can_release_during_attack_or_hold_at_the_peak() {
    let mut envelope = Envelope::ar("AR", 4.0 * DT, 2.0 * DT);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut envelope), [0.25]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.125, 0.0, 0.0]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<6>(&mut envelope), [0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.5, 0.0, 0.0]);

    let mut instant = Envelope::ar("Instant", 0.0, 0.0);
    instant.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut instant), [1.0]);
    instant.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<1>(&mut instant), [0.0]);
}

#[test]
fn ar_restarts_attack_from_the_current_release_level() {
    let mut envelope = Envelope::ar("AR", 2.0 * DT, 4.0 * DT);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<2>(&mut envelope), [0.5, 1.0]);

    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<2>(&mut envelope), [0.75, 0.5]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<3>(&mut envelope), [0.75, 1.0, 1.0]);
}

#[test]
fn adsr_holds_its_sustain_level_until_gate_off() {
    let mut envelope = Envelope::adsr("ADSR", 2.0 * DT, 2.0 * DT, 0.25, 2.0 * DT);
    assert_eq!(render::<2>(&mut envelope), [0.0; 2]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<4>(&mut envelope), [0.5, 1.0, 0.625, 0.25]);
    assert_eq!(render::<256>(&mut envelope), [0.25; 256]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<3>(&mut envelope), [0.125, 0.0, 0.0]);
}

#[test]
fn ad_retimes_an_active_attack_and_uses_release_as_decay() {
    let mut envelope = Envelope::ad("AD", 4.0 * DT, 4.0 * DT);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<1>(&mut envelope), [0.25]);
    envelope.set_parameter(Parameter::Attack(2.0 * DT));
    envelope.set_parameter(Parameter::Release(2.0 * DT));
    assert_eq!(render::<5>(&mut envelope), [0.625, 1.0, 0.5, 0.0, 0.0]);

    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<2>(&mut envelope), [0.5, 1.0]);
}

#[test]
fn ar_and_adsr_accept_their_runtime_shape_controls() {
    let mut ar = Envelope::ar("AR", 4.0 * DT, 4.0 * DT);
    ar.set_parameter(Parameter::Attack(2.0 * DT));
    ar.set_parameter(Parameter::SustainLevel(0.25));
    ar.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<3>(&mut ar), [0.5, 1.0, 1.0]);
    ar.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<1>(&mut ar), [0.75]);
    ar.set_parameter(Parameter::Release(2.0 * DT));
    assert_eq!(render::<3>(&mut ar), [0.375, 0.0, 0.0]);

    let mut adsr = Envelope::adsr("ADSR", 0.0, 4.0 * DT, 0.25, 2.0 * DT);
    adsr.set_parameter(Parameter::Decay(2.0 * DT));
    adsr.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<2>(&mut adsr), [0.625, 0.25]);
    adsr.set_parameter(Parameter::SustainLevel(0.5));
    adsr.set_parameter(Parameter::SustainTime(0.0));
    assert_eq!(render::<4>(&mut adsr), [0.5; 4]);
    adsr.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<2>(&mut adsr), [0.25, 0.0]);
}

#[test]
fn changing_mode_restarts_attack_from_the_current_level_when_gated() {
    let mut envelope = Envelope::ad("Env", 2.0 * DT, 2.0 * DT);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<3>(&mut envelope), [0.5, 1.0, 0.5]);

    envelope.set_parameter(Parameter::EnvelopeMode(EnvelopeMode::AR));
    assert_eq!(render::<3>(&mut envelope), [0.75, 1.0, 1.0]);
    envelope.set_parameter(Parameter::Gate(false));
    assert_eq!(render::<1>(&mut envelope), [0.5]);

    envelope.set_parameter(Parameter::parse_pair("envelope_mode", "adsr").unwrap());
    assert_eq!(render::<1>(&mut envelope), [0.0]);
    envelope.set_parameter(Parameter::Gate(true));
    assert_eq!(render::<5>(&mut envelope), [0.5, 1.0, 0.75, 0.5, 0.5]);
}

#[test]
fn extended_adsr_updates_its_decay_level_and_timed_sustain() {
    let mut envelope = Envelope::extended_adsr("Extended", 4.0 * DT, 4.0 * DT, 0.25, 4.0 * DT, 0.0, 4.0 * DT);
    let duration = (2.0 * DT).to_string();
    for (name, value) in [
        ("attack", duration.as_str()),
        ("decay_time", &duration),
        ("decay_level", "0.75"),
        ("sustain_time", &duration),
        ("sustain_level", "0.25"),
        ("release", &duration),
    ] {
        envelope.set_parameter(Parameter::parse_pair(name, value).unwrap());
    }
    envelope.set_parameter(Parameter::Attack(f64::NAN));
    envelope.set_parameter(Parameter::Decay(-1.0));
    assert_eq!(render::<9>(&mut envelope), [0.5, 1.0, 0.875, 0.75, 0.5, 0.25, 0.125, 0.0, 0.0]);
}

#[test]
fn toml_accepts_each_envelope_mode_regardless_of_case() {
    let parse_config = |mode: &str, fields: &str| {
        ModuleConfig::from_toml(&format!(
            "kind = \"envelope\"\nmode = \"{mode}\"\nname = \"Env\"\nattack_time = 0.01\n{fields}",
        ))
    };
    let adsr_fields = "decay_time = 0.1\nsustain_level = 0.5\nrelease_time = 0.2";
    let extended_fields = format!("{adsr_fields}\ndecay_level = 0.8\nsustain_time = 1.0");
    let (sender, _receiver) = sync_channel(1);
    for (mode, expected, fields) in [
        ("ad", EnvelopeMode::AD, "decay_time = 0.1"),
        ("ar", EnvelopeMode::AR, "release_time = 0.2"),
        ("adsr", EnvelopeMode::ADSR, adsr_fields),
        ("extended_adsr", EnvelopeMode::ExtendedADSR, &extended_fields),
    ] {
        for spelling in [mode.to_owned(), mode.to_ascii_uppercase()] {
            let config = parse_config(&spelling, fields).unwrap();
            assert!(matches!(config, ModuleConfig::Envelope { mode, .. } if mode == expected));
            assert_eq!(config.build(sender.clone()).unwrap().name(), "Env");
        }
    }
    assert!(parse_config("unknown", adsr_fields).is_err());
    assert!(parse_config("ar", "").is_err());
    assert!(parse_config("extended_adsr", adsr_fields).is_err());
    for field in ["decay_level = 0.8", "sustain_time = 1.0"] {
        let error = parse_config("adsr", &format!("{adsr_fields}\n{field}")).unwrap_err();
        assert!(error.to_string().contains("require mode = \"extended_adsr\""));
    }
}
