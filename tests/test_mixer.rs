use std::collections::HashMap;

use synth::modules::{ModuleConfig, Parameter, RtMessage};

#[test]
fn mixes_sparse_channels_and_accepts_live_gain_changes() {
    let config = ModuleConfig::from_toml(
        r#"
        kind = "mixer"
        name = "Mix"
        gains = { audio_in_1 = 0.5, audio_in_3 = 0.25 }
        "#,
    )
    .unwrap();
    let mut mixer = config.build().unwrap();
    let first = [0.5, -0.5];
    let ninth = [0.25, 0.5];
    let inputs = HashMap::from([
        ("audio_in_1".parse().unwrap(), first.as_slice()),
        ("audio_in_9".parse().unwrap(), ninth.as_slice()),
    ]);
    let mut output = [0.0; 2];

    mixer.sample(&inputs, &mut output);
    assert_eq!(output, [0.5, 0.25]);

    let message = RtMessage::new("Mix", Parameter::parse_pair("gain_9", "0").unwrap());
    assert_eq!(mixer.name(), message.receiver_module);
    mixer.set_parameter(message.value);
    mixer.sample(&inputs, &mut output);
    assert_eq!(output, [0.25, -0.25]);

    mixer.sample(&HashMap::new(), &mut output);
    assert_eq!(output, [0.0; 2]);
}
