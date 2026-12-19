use toml::{Table, Value};

use synth::SequencerConfig;

#[test]
fn decodes_notes_and_rests_in_step_order() {
    let mut table = r#"
        bpm = 60
        frequency_targets = ["Wave1", "Filter1"]
        steps = [{ note = "F#4", gate = 0.8 }, { frequency = 0, gate = 0 }]
    "#
    .parse::<Table>()
    .unwrap();
    let config = SequencerConfig::from_toml_table(&table).unwrap();
    assert_eq!(config.bpm, 60.0);
    assert_eq!(config.frequency_targets, ["Wave1", "Filter1"]);
    assert!(config.gate_targets.is_empty());
    assert_eq!(config.steps[0].frequency, 369.99);
    assert_eq!(config.steps[1].frequency, 0.0);
    assert_eq!(config.steps[1].gate, 0.0);

    table["steps"][1]["gate"] = Value::Integer(2);
    let error = SequencerConfig::from_toml_table(&table).unwrap_err();
    assert_eq!(error.to_string(), "steps[1].gate must be in 0..=1");
}

#[test]
fn rejects_invalid_notes_and_duplicate_pitch_fields() {
    let table = r#"bpm = 60
steps = [{ note = "A", gate = 1 }]"#
        .parse::<Table>()
        .unwrap();
    let error = SequencerConfig::from_toml_table(&table).unwrap_err();
    assert!(error.to_string().contains("steps[0]: note must be a quoted note with an octave"));

    let table = r#"bpm = 60
steps = [{ note = "A4", frequency = 440, gate = 1 }]"#
        .parse::<Table>()
        .unwrap();
    let error = SequencerConfig::from_toml_table(&table).unwrap_err();
    assert_eq!(error.to_string(), "steps[0]: specify only one of note and frequency");
}
