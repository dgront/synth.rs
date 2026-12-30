use std::collections::HashMap;
use std::fs;
use std::sync::mpsc::sync_channel;
use std::time::{SystemTime, UNIX_EPOCH};

use askama::Template;
use axum::http::StatusCode;
use axum::Json;
use synth::modules::{modules_from_toml_table, EnvelopeMode, Input, Module, ModuleConfig, Parameter, VCA};
use synth::Sequencer;

use crate::quad::{
    list_presets, panel_settings, playback_control, quad_rt_message, send_control, ControlMessage, ControlValue, QuadPage,
};
use crate::AudioPlayback;

fn number(id: &str, value: f64) -> ControlMessage {
    ControlMessage { id: id.into(), value: ControlValue::Number(value) }
}

#[test]
fn maps_master_volume_to_master_gain() {
    for value in [0.0, 0.4, 1.0] {
        let message = number("master-volume", value);
        let mapped = quad_rt_message(message).unwrap();
        assert_eq!(mapped.receiver_module, "master");
        assert!(matches!(mapped.value, Parameter::Gain(gain) if gain == value));
    }
}

#[test]
fn rejects_invalid_master_volume_and_unmapped_controls() {
    for value in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
        let message = number("master-volume", value);
        assert!(matches!(quad_rt_message(message), Err(StatusCode::BAD_REQUEST)));
    }
    for id in ["voice-5-filter-cutoff", "mixer-channel-01", "voice-1-osc-tune", "seq-1-step-9-pitch"] {
        assert!(matches!(quad_rt_message(number(id, 1.0)), Err(StatusCode::NOT_FOUND)));
    }
}

#[tokio::test]
async fn bpm_changes_the_selected_sequencers_step_timing() {
    let (audio, commands) = sync_channel(1);
    let (output, events) = sync_channel(2);
    let mut sequencer = Sequencer::new("seq-3", output);
    sequencer.connect_frequency("Osc");
    sequencer.set_steps(vec![(440.0, 1.0), (660.0, 1.0)]);
    sequencer.set_parameter(Parameter::StepsPerBeat(4));
    let inputs = HashMap::new();
    let mut block = [0.0; 3000]; // Half a step at 120 BPM.
    sequencer.sample(&inputs, &mut block);
    assert!(matches!(events.try_recv().unwrap().value, Parameter::Frequency(440.0)));

    for bpm in [9.0, 301.0] {
        let request = Json(number("seq-3-bpm", bpm));
        assert_eq!(send_control(&audio, request.0), Err(StatusCode::BAD_REQUEST));
    }
    assert!(matches!(quad_rt_message(number("seq-3-bpm", 10.0)).unwrap().value, Parameter::Bpm(10.0)));
    let request = Json(number("seq-3-bpm", 240.0));
    assert_eq!(send_control(&audio, request.0), Ok(StatusCode::NO_CONTENT));
    let command = commands.try_recv().unwrap();
    assert_eq!(command.receiver_module, sequencer.name());
    sequencer.set_parameter(command.value);

    sequencer.sample(&inputs, &mut block[..1500]);
    assert!(events.try_recv().is_err());
    sequencer.sample(&inputs, &mut block[..1]);
    assert!(matches!(events.try_recv().unwrap().value, Parameter::Frequency(660.0)));
}

#[tokio::test]
async fn queues_sequencer_pitch_gate_and_enabled_edits() {
    let (sender, receiver) = sync_channel(1);
    for (field, value) in [("pitch", "440"), ("gate", "0"), ("enable", "false")] {
        let payload = format!(r#"{{"id":"seq-4-step-8-{field}","value":{value}}}"#);
        let request = Json::<ControlMessage>::from_bytes(payload.as_bytes()).unwrap();
        assert_eq!(send_control(&sender, request.0), Ok(StatusCode::NO_CONTENT));
        let message = receiver.try_recv().unwrap();
        assert_eq!(message.receiver_module, "seq-4");
        assert!(matches!(
            (field, message.value),
            ("pitch", Parameter::StepFrequency(7, 440.0))
                | ("gate", Parameter::StepGate(7, 0.0))
                | ("enable", Parameter::StepEnabled(7, false))
        ));
    }

    let invalid = Json(number("seq-4-step-8-gate", -0.05));
    assert_eq!(send_control(&sender, invalid.0), Err(StatusCode::BAD_REQUEST));
}

#[test]
fn maps_voice_controls_for_all_four_voices() {
    let controls = [
        ("osc-waveform", r#""triangle""#, "osc", "Waveform(Triangle)"),
        ("osc-gate", "false", "osc", "Gate(false)"),
        ("osc-voices", "3", "osc", "Voices(3)"),
        ("osc-detune", "0.12", "osc", "Detune(0.12)"),
        ("lfo-rate", "0.7", "lfo", "Frequency(0.7)"),
        ("lfo-depth", "0", "lfo", "Depth(0.0)"),
        ("lfo-depth", "0.1", "lfo", "Depth(0.1)"),
        ("filter-type", r#""lowpass""#, "filter", "FilterMode(LowPass)"),
        ("filter-type", r#""highpass""#, "filter", "FilterMode(HighPass)"),
        ("filter-type", r#""bandpass""#, "filter", "FilterMode(BandPass)"),
        ("filter-cutoff", "850", "filter", "Frequency(850.0)"),
        ("filter-resonance", "1.2", "filter", "Resonance(1.2)"),
        ("filter-env", "0", "filter", "Depth(0.0)"),
        ("envelope-attack", "0", "envelope", "Attack(0.0)"),
        ("envelope-attack", "1", "envelope", "Attack(1.0)"),
        ("envelope-mode", r#""ad""#, "envelope", "EnvelopeMode(AD)"),
        ("envelope-mode", r#""ar""#, "envelope", "EnvelopeMode(AR)"),
        ("envelope-mode", r#""AR""#, "envelope", "EnvelopeMode(AR)"),
        ("envelope-decay-release", "0.24", "envelope", "Release(0.24)"),
    ];
    for voice in 1..=4 {
        for (control, value, target, parameter) in controls {
            let payload = format!(r#"{{"id":"voice-{voice}-{control}","value":{value}}}"#);
            let Json(request) = Json::<ControlMessage>::from_bytes(payload.as_bytes()).unwrap();
            let message = quad_rt_message(request).unwrap();
            assert_eq!(message.receiver_module, format!("voice-{voice}-{target}"));
            assert_eq!(format!("{:?}", message.value), parameter);
        }
    }
}

#[test]
fn quad_renders_preset_options_and_initial_envelope_modes() {
    let source = include_str!("../../instruments/quad/glass_geometry.toml");
    let patch = source.parse().unwrap();
    let configs = modules_from_toml_table(&patch).unwrap();
    let presets = list_presets(std::path::Path::new("instruments/quad")).unwrap();
    let settings = panel_settings(source).unwrap();
    let page = QuadPage { presets: &presets, selected: 0, settings: &settings, paused: false }.render().unwrap();
    assert!(page.contains(r#"id="transport-play" aria-pressed="true""#));
    assert!(page.contains(r#"id="transport-pause" aria-pressed="false""#));
    assert!(!page.contains("transport-save"));
    assert!(page.contains(r#"<option value="0" selected>"#));
    assert!(page.contains("glass_geometry.toml"));
    assert!(page.contains(r#"method="post" action="/preset""#));
    let voices = [
        (1, EnvelopeMode::AD, "ad"),
        (2, EnvelopeMode::AR, "ar"),
        (3, EnvelopeMode::AD, "ad"),
        (4, EnvelopeMode::AR, "ar"),
    ];
    for (index, mode, choice) in voices {
        let name = format!("voice-{index}-envelope");
        let config = configs.iter().find(|config| config.name() == name).unwrap();
        assert!(matches!(config, ModuleConfig::Envelope { mode: configured, .. } if *configured == mode));
        let value = format!("data-preset-id=\"{name}-mode\" data-value=\"{choice}\"");
        assert!(page.contains(&value));
    }
}

#[test]
fn quad_lists_toml_files_and_renders_the_selected_patch_settings() {
    let id = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let directory = std::env::temp_dir().join(format!("quad-presets-{}-{id}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let source = include_str!("../../instruments/quad/glass_geometry.toml");
    let alternate = source.replace("name = \"master\"\ngain = 0.7", "name = \"master\"\ngain = 0.23")
        .replacen("kind = \"biquad_filter\"", "kind = \"biquad_filter\"\nmode = \"highpass\"", 1);
    fs::write(directory.join("z & alternate.toml"), &alternate).unwrap();
    fs::write(directory.join("a.toml"), source).unwrap();
    fs::write(directory.join("ignore.txt"), source).unwrap();
    fs::create_dir(directory.join("folder.toml")).unwrap();
    let presets = list_presets(&directory).unwrap();
    fs::remove_dir_all(&directory).unwrap();

    let settings = panel_settings(&alternate).unwrap();
    let page = QuadPage { presets: &presets, selected: 1, settings: &settings, paused: true }.render().unwrap();
    assert!(page.contains(r#"id="transport-play" aria-pressed="false""#));
    assert!(page.contains(r#"id="transport-pause" aria-pressed="true""#));
    assert!(page.contains(r#"<option value="0">a.toml</option>"#));
    assert!(page.contains(r#"<option value="1" selected>z &#38; alternate.toml</option>"#));
    assert!(!page.contains("ignore.txt"));
    assert!(!page.contains("folder.toml"));
    assert!(page.contains(r#"data-preset-id="master-volume" data-value="0.23""#));
    assert!(page.contains(r#"data-preset-id="voice-1-filter-type" data-value="highpass""#));
    assert!(page.contains(r#"data-preset-id="voice-2-filter-type" data-value="lowpass""#));
}

#[test]
fn maps_mixer_channels_and_shared_effects() {
    for channel in 1..=4 {
        let message = quad_rt_message(number(&format!("mixer-channel-{channel}"), 0.5)).unwrap();
        assert_eq!(message.receiver_module, "mixer");
        assert!(matches!(message.value, Parameter::ChannelGain(index, 0.5) if index == channel));
    }
    let controls = [
        ("chorus-rate", "chorus", "Frequency(0.5)"),
        ("chorus-depth", "chorus", "Depth(0.5)"),
        ("chorus-mix", "chorus", "Mix(0.5)"),
        ("reverb-room", "reverb", "RoomSize(0.5)"),
        ("reverb-damping", "reverb", "Damping(0.5)"),
        ("reverb-mix", "reverb", "Mix(0.5)"),
    ];
    for (id, target, parameter) in controls {
        let message = quad_rt_message(number(id, 0.5)).unwrap();
        assert_eq!(message.receiver_module, target);
        assert_eq!(format!("{:?}", message.value), parameter);
    }
}

#[test]
fn validates_control_types_and_ranges() {
    for (id, value) in [
        ("voice-1-osc-voices", "1.5"),
        ("voice-1-osc-voices", "9"),
        ("voice-1-osc-gate", "1"),
        ("voice-1-osc-waveform", r#""noise""#),
        ("voice-1-lfo-depth", "0.11"),
        ("voice-1-filter-type", r#""invalid""#),
        ("voice-1-filter-type", "1"),
        ("voice-1-filter-cutoff", "0"),
        ("voice-1-filter-resonance", "-1"),
        ("voice-1-envelope-attack", "-0.1"),
        ("voice-1-envelope-attack", "1.005"),
        ("voice-1-envelope-mode", r#""invalid""#),
        ("mixer-channel-1", "1.1"),
        ("chorus-depth", r#""0.4""#),
    ] {
        let payload = format!(r#"{{"id":"{id}","value":{value}}}"#);
        let Json(request) = Json::<ControlMessage>::from_bytes(payload.as_bytes()).unwrap();
        assert!(matches!(quad_rt_message(request), Err(StatusCode::BAD_REQUEST)), "{id}");
    }
}

#[test]
fn play_and_pause_update_the_same_playback_session() {
    let (sender, receiver) = sync_channel(1);
    let audio = AudioPlayback {
        sender,
        activity: Default::default(),
        stop: Default::default(),
        paused: Default::default(),
        thread: std::thread::spawn(|| {}),
    };
    let request = |id: &str| ControlMessage { id: id.into(), value: ControlValue::Boolean(true) };

    assert_eq!(playback_control(&audio, request("transport-pause")), Ok(StatusCode::NO_CONTENT));
    assert!(audio.is_paused());
    assert_eq!(playback_control(&audio, number("transport-play", 1.0)), Err(StatusCode::BAD_REQUEST));
    assert!(receiver.try_recv().is_err());
    assert_eq!(playback_control(&audio, number("master-volume", 0.5)), Ok(StatusCode::NO_CONTENT));
    assert!(matches!(receiver.try_recv().unwrap().value, Parameter::Gain(0.5)));
    assert_eq!(playback_control(&audio, request("transport-play")), Ok(StatusCode::NO_CONTENT));
    assert!(!audio.is_paused());
    assert!(!audio.stop.load(std::sync::atomic::Ordering::Relaxed));
    audio.stop().unwrap();
}

#[tokio::test]
async fn queues_voice_changes_directly() {
    let (sender, receiver) = sync_channel(1);
    let request = Json(number("voice-4-filter-cutoff", 1500.0));
    assert_eq!(send_control(&sender, request.0), Ok(StatusCode::NO_CONTENT));
    let message = receiver.try_recv().unwrap();
    assert_eq!(message.receiver_module, "voice-4-filter");
    assert!(matches!(message.value, Parameter::Frequency(1500.0)));
}

#[tokio::test]
async fn master_volume_can_mute_and_restore_audio() {
    let (sender, receiver) = sync_channel(1);
    let mut master = VCA::new("master");
    let input = [1.0, -0.5];
    let inputs = HashMap::from([(Input::AudioIn, input.as_slice())]);
    let mut output = [0.0; 2];

    for gain in [0.0, 0.5] {
        let request = number("master-volume", gain);
        assert_eq!(send_control(&sender, request), Ok(StatusCode::NO_CONTENT));
        let message = receiver.try_recv().unwrap();
        assert_eq!(message.receiver_module, master.name());
        master.set_parameter(message.value);
        master.sample(&inputs, &mut output);
        assert_eq!(output, input.map(|sample| sample * gain as f32));
    }
}

#[tokio::test]
async fn reports_an_unavailable_audio_queue() {
    let (sender, receiver) = sync_channel(0);
    let request = || Json(number("master-volume", 0.5));
    assert_eq!(send_control(&sender, request().0), Err(StatusCode::SERVICE_UNAVAILABLE));
    drop(receiver);
    assert_eq!(send_control(&sender, request().0), Err(StatusCode::SERVICE_UNAVAILABLE));
}
