use std::sync::mpsc::sync_channel;

use toml::{Table, Value};

use synth::modules::Parameter;
use synth::settings::SAMPLING_RATE;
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

#[test]
fn fractional_gates_close_on_schedule_and_full_gates_keep_their_tie() {
    let table = r#"
        bpm = 120
        beats_per_bar = 3
        gate_targets = ["Env"]
        steps = [{ note = "A4", gate = 0.5 }, { note = "B4", gate = 1 }, { note = "C4", gate = 1 }]
    "#.parse::<Table>().unwrap();
    let (sender, _receiver) = sync_channel(1);
    let config = SequencerConfig::from_toml_table(&table).unwrap();
    let mut sequencer = config.build(sender).unwrap();
    let mut gates = Vec::new();
    for frame in [0, 11_999, 12_000, 24_000, 48_000, 72_000, 84_000] {
        sequencer.advance_to(frame, |_, value| {
            if let Parameter::Gate(open) = value {
                gates.push((frame, open));
            }
        });
    }
    assert_eq!(gates, [(0, true), (12_000, false), (24_000, true), (84_000, false)]);
}

#[test]
fn beats_per_bar_must_be_a_positive_integer() {
    for beats in ["0", "-1", "3.5"] {
        let source = format!("bpm = 120\nbeats_per_bar = {beats}\nsteps = [{{ note = \"A4\", gate = 1 }}]");
        let table = source.parse::<Table>().unwrap();
        let error = SequencerConfig::from_toml_table(&table).unwrap_err();
        assert_eq!(error.to_string(), "beats_per_bar must be a positive integer");
    }
}

#[test]
fn fractional_step_lengths_do_not_accumulate_rounding_error() {
    let table = r#"
        bpm = 137
        beats_per_bar = 3
        steps = [{ note = "A4", gate = 1 }, { note = "B4", gate = 1 }, { note = "C4", gate = 1 }]
    "#.parse::<Table>().unwrap();
    let (sender, _receiver) = sync_channel(1);
    let config = SequencerConfig::from_toml_table(&table).unwrap();
    let mut sequencer = config.build(sender).unwrap();
    let downbeat = (60.0 * SAMPLING_RATE / 137.0 * 3.0 * 300.0).round() as u64;

    sequencer.advance_to(downbeat - 1, |_, _| {});
    assert_eq!(sequencer.next_event_frame(), downbeat);
}
