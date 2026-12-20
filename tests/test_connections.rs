use std::collections::HashMap;
use std::sync::mpsc::sync_channel;

use synth as sequencer;
use synth::modules::{modules_from_toml_table, Input, Parameter};
use synth::settings::BUFFER_FRAMES;
use synth::{modules, settings, sound};
use toml::Table;

#[allow(dead_code)]
#[path = "../src/devices.rs"]
mod devices;
#[path = "../src/io_utils.rs"]
mod io_utils;
#[allow(dead_code)]
#[path = "../src/keyboard.rs"]
mod keyboard;
#[path = "../src/notes.rs"]
mod notes;
#[allow(dead_code)]
#[path = "../src/synthesizer.rs"]
mod synthesizer;
use synthesizer::{advance_sequencers, read_connections, read_sequencers, validate_patch};

const PATCH: &str = r#"
[[modules]]
kind = "oscillator"
name = "Wave"
frequency = 440
frequency_ratio = 0
gate = true
waveform = "sine"

[[modules]]
kind = "vca"
name = "Amp"
gain = 1

[[connections]]
module = "Wave"
output = 10

[[connections]]
module = "Amp"
output = 1000000000
inputs = { audio_in = 10 }
"#;

#[test]
fn reads_connections_in_order_and_compacts_sparse_buffer_ids() {
    let table = PATCH.parse::<Table>().unwrap();
    let modules = modules_from_toml_table(&table).unwrap();
    let connections = read_connections(&table).unwrap();
    let buffers = validate_patch(&modules, &connections, None, &[]).unwrap();

    assert_eq!(connections[0].module_id, "Wave");
    assert!(connections[0].inputs.is_empty());
    assert_eq!(connections[1].module_id, "Amp");
    assert_eq!(connections[1].inputs[&Input::AudioIn], 10);
    assert_eq!(buffers.len(), 2);
    assert_eq!(buffers[&10], 0);
    assert_eq!(buffers[&1_000_000_000], 1);
}

#[test]
fn rejects_connections_to_later_outputs() {
    let table = PATCH.parse::<Table>().unwrap();
    let modules = modules_from_toml_table(&table).unwrap();
    let mut connections = read_connections(&table).unwrap();
    connections.swap(0, 1);

    let error = validate_patch(&modules, &connections, None, &[]).unwrap_err();
    assert!(error.to_string().contains("requires an earlier producer of buffer 10"));
}

#[test]
fn reports_unknown_input_ports_with_connection_index() {
    let table = PATCH.replace("audio_in", "audio").parse::<Table>().unwrap();
    let error = read_connections(&table).err().unwrap();

    assert_eq!(error.to_string(), "connections[1]: unknown input port \"audio\"");
}

const SINGLE_SEQUENCER: &str = r#"
[sequencer]
bpm = 120
steps = [{ note = "A4", gate = 1 }]
"#;

const MULTIPLE_SEQUENCERS: &str = r#"
[[sequencers]]
bpm = 120
beats_per_bar = 3
frequency_targets = ["First"]
steps = [{ note = "A4", gate = 1 }, { note = "C4", gate = 1 }, { note = "C4", gate = 1 }]

[[sequencers]]
bpm = 80
beats_per_bar = 2
frequency_targets = ["Second"]
steps = [
    { note = "A4", gate = 1 }, { note = "C4", gate = 1 },
    { note = "C4", gate = 1 }, { note = "C4", gate = 1 },
]
"#;

#[test]
fn reads_zero_one_or_multiple_sequencers() {
    assert!(read_sequencers(&Table::new()).unwrap().is_empty());
    let single = read_sequencers(&SINGLE_SEQUENCER.parse().unwrap()).unwrap();
    assert_eq!(single.len(), 1);
    assert_eq!(single[0].beats_per_bar, 4);

    let tracks = read_sequencers(&MULTIPLE_SEQUENCERS.parse().unwrap()).unwrap();
    assert_eq!(tracks.len(), 2);
    assert_eq!((tracks[0].bpm, tracks[0].beats_per_bar), (120.0, 3));
    assert_eq!((tracks[1].bpm, tracks[1].beats_per_bar), (80.0, 2));
    let both = format!("{SINGLE_SEQUENCER}\n{MULTIPLE_SEQUENCERS}").parse().unwrap();
    assert!(read_sequencers(&both).is_err());
}

#[test]
fn tracks_with_different_meters_and_tempos_play_downbeats_together() {
    let configs = read_sequencers(&MULTIPLE_SEQUENCERS.parse().unwrap()).unwrap();
    let (sender, _receiver) = sync_channel(1);
    let mut tracks: Vec<_> = configs.into_iter().map(|config| config.build(sender.clone()).unwrap())
        .collect();
    let bar_frames = 72_000; // Both tracks span 1.5 seconds at 48 kHz.
    let mut downbeats = Vec::new();
    for frame in (0..2 * bar_frames + BUFFER_FRAMES).step_by(BUFFER_FRAMES) {
        advance_sequencers(&mut tracks, frame as u64, |target, value| {
            if matches!(value, Parameter::Frequency(440.0)) {
                downbeats.push((frame, target.to_owned()));
            }
        });
    }

    let expected: Vec<_> = (0..=2).flat_map(|bar| {
        let frame = (bar * bar_frames).div_ceil(BUFFER_FRAMES) * BUFFER_FRAMES;
        [(frame, "First".into()), (frame, "Second".into())]
    }).collect();
    assert_eq!(downbeats, expected);
}

#[test]
fn quad_patch_renders_two_voices_with_two_empty_tracks() {
    let patch = include_str!("../instruments/quad/glass_geometry.toml").parse::<Table>().unwrap();
    let configs = modules_from_toml_table(&patch).unwrap();
    let connections = read_connections(&patch).unwrap();
    let tracks = read_sequencers(&patch).unwrap();
    let buffers = validate_patch(&configs, &connections, None, &tracks).unwrap();
    assert_eq!(tracks.iter().map(|track| track.steps.len()).collect::<Vec<_>>(), [8, 5, 0, 0]);

    let mut modules: HashMap<_, _> = configs.into_iter()
        .map(|config| (config.name().to_owned(), config.build().unwrap())).collect();
    let (sender, _receiver) = sync_channel(1);
    let mut tracks: Vec<_> = tracks.into_iter().map(|track| track.build(sender.clone()).unwrap()).collect();
    for track in &mut tracks[2..] {
        assert_eq!(track.next_event_frame(), u64::MAX);
        track.advance_to(0, |_, _| panic!("an empty track emitted a message"));
    }

    let mut samples = vec![[0.0; BUFFER_FRAMES]; buffers.len()];
    let mut voice_peaks = [0.0f32; 4];
    let mut master_peak = 0.0f32;
    for frame in (0..3 * settings::SAMPLING_RATE as usize).step_by(BUFFER_FRAMES) {
        advance_sequencers(&mut tracks, frame as u64, |target, value| modules.get_mut(target).unwrap().set_parameter(value));
        for connection in &connections {
            let (earlier, output) = samples.split_at_mut(buffers[&connection.output]);
            let inputs = connection.inputs.iter().map(|(&port, id)| (port, earlier[buffers[id]].as_slice())).collect();
            modules.get_mut(&connection.module_id).unwrap().sample(&inputs, &mut output[0]);
        }
        for (index, peak) in voice_peaks.iter_mut().enumerate() {
            let output = &samples[5 * index + 4];
            *peak = output.iter().map(|sample| sample.abs()).fold(*peak, f32::max);
        }
        let master = samples.last().unwrap();
        assert!(master.iter().all(|sample| sample.is_finite()));
        master_peak = master.iter().map(|sample| sample.abs()).fold(master_peak, f32::max);
    }
    assert!(voice_peaks[..2].iter().all(|&peak| peak > 0.0), "{voice_peaks:?}");
    assert_eq!(voice_peaks[2..], [0.0, 0.0]);
    assert!((0.0..=1.0).contains(&master_peak) && master_peak > 0.0, "{master_peak}");
}
