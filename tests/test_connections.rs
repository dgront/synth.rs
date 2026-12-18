use synth as sequencer;
use synth::modules::{modules_from_toml_table, Input};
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
use synthesizer::{read_connections, validate_patch};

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
    let buffers = validate_patch(&modules, &connections, None, None).unwrap();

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

    let error = validate_patch(&modules, &connections, None, None).unwrap_err();
    assert!(error.to_string().contains("requires an earlier producer of buffer 10"));
}

#[test]
fn reports_unknown_input_ports_with_connection_index() {
    let table = PATCH.replace("audio_in", "audio").parse::<Table>().unwrap();
    let error = read_connections(&table).err().unwrap();

    assert_eq!(error.to_string(), "connections[1]: unknown input port \"audio\"");
}
