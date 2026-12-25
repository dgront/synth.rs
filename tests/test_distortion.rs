use std::collections::HashMap;
use std::sync::mpsc::sync_channel;

use synth::modules::{Distortion, DistortionMode, Input, Module, ModuleConfig, Parameter};

fn render<const N: usize>(module: &mut dyn Module, audio: [f32; N]) -> [f32; N] {
    let inputs = HashMap::from([(Input::AudioIn, audio.as_slice())]);
    let mut output = [0.0; N];
    module.sample(&inputs, &mut output);
    output
}

#[test]
fn defaults_to_soft_clip_and_accepts_a_runtime_mode_change() {
    let mut distortion = Distortion::new("Distortion");
    let audio = [-4.0, -1.0, 0.0, 1.0, 4.0];
    assert_eq!(render(&mut distortion, audio), [-1.0, -28.0 / 36.0, 0.0, 28.0 / 36.0, 1.0]);
    let near_saturation = render(&mut distortion, [-2.983_255_6, 2.983_255_6]);
    assert!(near_saturation.iter().all(|sample| sample.abs() <= 1.0));

    distortion.set_parameter(Parameter::parse_pair("distortion_mode", "hard_clip").unwrap());
    assert_eq!(render(&mut distortion, [-2.0, -0.5, 0.0, 0.5, 2.0]), [-1.0, -0.5, 0.0, 0.5, 1.0]);
}

#[test]
fn both_fully_wet_modes_are_symmetric_and_bounded() {
    for mode in [DistortionMode::HardClip, DistortionMode::SoftClip] {
        let mut distortion = Distortion::from_attrs("Distortion", mode, 3.0, 1.0);
        for index in 0..=512 {
            let input = index as f32 / 256.0;
            let [positive, negative] = render(&mut distortion, [input, -input]);
            assert!((0.0..=1.0).contains(&positive));
            assert_eq!(positive, -negative);
        }
    }
}

#[test]
fn drive_affects_the_wet_signal_and_mix_blends_in_the_original_input() {
    let mut distortion = Distortion::from_attrs("Distortion", DistortionMode::HardClip, 1.0, 1.0);
    assert_eq!(render(&mut distortion, [0.75]), [0.75]);

    distortion.set_parameter(Parameter::parse_pair("drive", "2").unwrap());
    assert_eq!(render(&mut distortion, [0.75]), [1.0]);

    distortion.set_parameter(Parameter::Mix(0.25));
    assert_eq!(render(&mut distortion, [0.75]), [0.8125]);
    distortion.set_parameter(Parameter::Mix(-0.1));
    assert_eq!(render(&mut distortion, [0.75]), [0.75]);

    distortion.set_parameter(Parameter::Mix(2.0));
    distortion.set_parameter(Parameter::Drive(-1.0));
    assert_eq!(render(&mut distortion, [0.75]), [0.0]);
}

#[test]
fn toml_builds_distortion_with_defaults_or_explicit_settings() {
    let base = "kind = \"distortion\"\nname = \"GrowlDistortion\"\n";
    let (sender, _receiver) = sync_channel(1);
    let mut defaults = ModuleConfig::from_toml(base).unwrap().build(sender.clone()).unwrap();
    assert_eq!(render(defaults.as_mut(), [1.0]), [28.0 / 36.0]);

    let config = format!("{base}mode = \"hard_clip\"\ndrive = 3.0\nmix = 0.5");
    let mut distortion = ModuleConfig::from_toml(&config).unwrap().build(sender).unwrap();
    assert_eq!(distortion.name(), "GrowlDistortion");
    assert_eq!(render(distortion.as_mut(), [0.5]), [0.75]);

    assert!(ModuleConfig::from_toml(&format!("{base}mode = \"unknown\"")).is_err());
}
