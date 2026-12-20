use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::sync::atomic::{AtomicUsize, Ordering};

use synth::modules::{load_modules, Input, ModuleConfig};
use synth::sound::SoundWave;

fn load_test_modules(source: &str) -> io::Result<Vec<ModuleConfig>> {
    static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);

    let (path, mut file) = loop {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("synth-modules-{}-{id}.toml", std::process::id()));
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => break (path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(source.as_bytes());
    drop(file);
    let result = written.and_then(|()| load_modules(&path));
    fs::remove_file(path)?;
    result
}

#[test]
fn builds_vca_with_configured_name_and_gain() {
    let config = ModuleConfig::VCA { name: "Amp".into(), gain: 0.25 };
    let mut module = config.build().unwrap();
    let input = [1.0, -0.5];
    let mut output = [0.0; 2];

    module.sample(&HashMap::from([(Input::AudioIn, input.as_slice())]), &mut output);

    assert_eq!(module.name(), "Amp");
    assert_eq!(output, [0.25, -0.125]);
}

#[test]
fn reads_modules_in_file_order() {
    let configs = load_test_modules(
        r#"
        [[modules]]
        kind = "unison_oscillator"
        name = "Wave1"
        n_voices = 5
        detune_fraction = 0.5

        [[modules]]
        kind = "vca"
        name = "Amp"
        gain = 1
        "#,
    )
    .unwrap();

    assert!(matches!(
        configs.as_slice(),
        [
            ModuleConfig::UnisonOscillator {
                name: wave, n_voices: 5, frequency: 440.0, detune_fraction: 0.5, gate: false,
                waveform: SoundWave::Sine, bandlimited: true,
            },
            ModuleConfig::VCA { name: amp, gain: 1.0 },
        ] if wave == "Wave1" && amp == "Amp"
    ));
}

#[test]
fn reports_module_index_and_invalid_field() {
    let error = load_test_modules(
        r#"
        [[modules]]
        kind = "unison_oscillator"
        name = "Wave1"
        n_voices = 0
        detune_fraction = 0.5
        "#,
    )
    .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    assert_eq!(error.to_string(), "modules[0]: n_voices must be a positive integer");
}

#[test]
fn oscillator_pitch_accepts_a_note_or_frequency_and_defaults_to_a4() {
    let oscillator = "kind = \"oscillator\"\nname = \"Lead\"\ngate = true\nwaveform = \"sine\"\n";
    let default = ModuleConfig::from_toml(oscillator).unwrap();
    assert!(matches!(default, ModuleConfig::Oscillator { frequency: 440.0, .. }));
    let note = ModuleConfig::from_toml(&format!("{oscillator}note = \"A4\"")).unwrap();
    assert!(matches!(note, ModuleConfig::Oscillator { frequency: 440.0, frequency_ratio: 0.0, .. }));
    let numeric = ModuleConfig::from_toml(&format!("{oscillator}frequency = 440\nfrequency_ratio = -12")).unwrap();
    assert!(matches!(numeric, ModuleConfig::Oscillator { frequency: 440.0, frequency_ratio: -12.0, .. }));

    let error = ModuleConfig::from_toml(&format!("{oscillator}note = \"A4\"\nfrequency = 440")).unwrap_err();
    assert_eq!(error.to_string(), "specify only one of note and frequency");
    let error = ModuleConfig::from_toml(&format!("{oscillator}frequency = \"440\"")).unwrap_err();
    assert_eq!(error.to_string(), "frequency must be a finite number");
}

#[test]
fn filter_cutoffs_accept_notes_and_numeric_frequencies() {
    let low_pass = "kind = \"low_pass_filter\"\nname = \"Filter\"\ndepth = 1\n";
    let biquad = "kind = \"biquad_filter\"\nname = \"Filter\"\ndepth = 1\nresonance = 1\n";
    let config = ModuleConfig::from_toml(&format!("{low_pass}cutoff_note = \"A4\"")).unwrap();
    assert!(matches!(config, ModuleConfig::LowPassFilter { cutoff: 440.0, .. }));
    let config = ModuleConfig::from_toml(&format!("{biquad}cutoff_note = \"Bb3\"")).unwrap();
    assert!(matches!(config, ModuleConfig::BiquadFilter { cutoff: 233.08, .. }));
    let config = ModuleConfig::from_toml(&format!("{biquad}cutoff = 440")).unwrap();
    assert!(matches!(config, ModuleConfig::BiquadFilter { cutoff: 440.0, .. }));

    let source = format!("{low_pass}cutoff_note = \"A4\"\ncutoff = 440");
    let error = ModuleConfig::from_toml(&source).unwrap_err();
    assert_eq!(error.to_string(), "specify only one of cutoff_note and cutoff");
}
