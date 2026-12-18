use std::collections::HashMap;

use synth::modules::{Freeverb, Input, Module, ModuleConfig, Parameter, RtMessage};
use synth::settings::BUFFER_FRAMES;

#[test]
fn configured_freeverb_passes_dry_audio_after_mix_message() {
    let config = ModuleConfig::from_toml(
        r#"
        kind = "freeverb"
        name = "Reverb"
        room_size = 0.5
        damping = 0.5
        mix = 1.0
        "#,
    )
    .unwrap();
    let mut reverb = config.build().unwrap();
    let mut dry = [0.0; BUFFER_FRAMES];
    dry[0] = 0.5;
    dry[1] = -0.25;
    let inputs = HashMap::from([(Input::AudioIn, dry.as_slice())]);
    let mut output = [0.0; BUFFER_FRAMES];

    reverb.sample(&inputs, &mut output);
    assert_eq!(output, [0.0; BUFFER_FRAMES]);

    let message = RtMessage::new("Reverb", Parameter::parse_pair("mix", "0").unwrap());
    assert_eq!(reverb.name(), message.receiver_module);
    reverb.set_parameter(message.value);
    reverb.sample(&inputs, &mut output);
    assert_eq!(output, dry);
}

#[test]
fn impulse_tail_responds_to_room_size_and_damping_messages() {
    let render = |room_size, damping| {
        let mut reverb = Freeverb::new("Reverb");
        for (key, value) in [("room_size", room_size), ("damping", damping), ("mix", "1")] {
            reverb.set_parameter(Parameter::parse_pair(key, value).unwrap());
        }

        let mut input = [0.0; BUFFER_FRAMES];
        input[0] = 1.0;
        let mut output = [0.0; BUFFER_FRAMES * 16];
        for block in output.chunks_mut(BUFFER_FRAMES) {
            reverb.sample(&HashMap::from([(Input::AudioIn, input.as_slice())]), block);
            input[0] = 0.0;
        }
        output
    };

    let short = render("0", "0.5");
    let long = render("1", "0.5");
    let undamped = render("1", "0");
    let late_energy = |output: &[f32]| {
        output[BUFFER_FRAMES * 8..].iter().map(|sample| sample * sample).sum::<f32>()
    };

    assert!(long.iter().all(|sample| sample.is_finite()));
    assert!(long[BUFFER_FRAMES..].iter().any(|sample| sample.abs() > 0.01));
    assert!(late_energy(&long) > late_energy(&short));
    assert_ne!(long, undamped);
}
