use std::collections::HashMap;

use synth::modules::{Module, ModuleConfig, Noise, NoiseColor, Parameter};
use synth::settings::SAMPLING_RATE;
use synth::Synthesizer;

fn render<const N: usize>(noise: &mut Noise) -> [f32; N] {
    let mut output = [0.0; N];
    noise.sample(&HashMap::new(), &mut output);
    output
}

#[test]
fn all_colors_are_bounded_and_colored_noise_has_less_high_frequency_energy() {
    let mut noise = Noise::new("Noise");
    for (name, minimum, maximum) in [("white", 1.8, 2.2), ("pink", 0.0, 1.5), ("brown", 0.0, 0.2)] {
        noise.set_parameter(Parameter::parse_pair("noise_color", name).unwrap());
        let output = render::<4096>(&mut noise);
        assert!(output.iter().all(|sample| (-1.0..=1.0).contains(sample)));
        assert!(output.iter().any(|sample| *sample > 0.0));
        assert!(output.iter().any(|sample| *sample < 0.0));
        let energy: f32 = output.iter().map(|sample| sample * sample).sum();
        let difference_energy: f32 = output.windows(2).map(|pair| (pair[1] - pair[0]).powi(2)).sum();
        assert!((minimum..maximum).contains(&(difference_energy / energy)), "{name}");
    }
}

#[test]
fn each_noise_module_has_its_own_random_stream() {
    let mut first = Noise::new("Noise");
    let mut second = Noise::new("Noise");
    assert_ne!(render::<16>(&mut first), render::<16>(&mut second));
}

#[test]
fn rate_holds_values_across_blocks_and_can_change_at_runtime() {
    let mut noise = Noise::new("Noise");
    let rate = (SAMPLING_RATE / 4.0).to_string();
    noise.set_parameter(Parameter::parse_pair("rate", &rate).unwrap());
    let first = render::<3>(&mut noise);
    let next = render::<5>(&mut noise);
    assert_eq!(first, [first[0]; 3]);
    assert_eq!(next[0], first[0]);
    assert_eq!(next[1..], [next[1]; 4]);
    assert_ne!(next[1], first[0]);

    noise.set_parameter(Parameter::Rate(SAMPLING_RATE));
    let output = render::<16>(&mut noise);
    assert!(output.windows(2).any(|pair| pair[0] != pair[1]));
}

#[test]
fn density_mutes_held_values_and_can_be_changed_independently_of_rate() {
    let mut noise = Noise::from_attrs("Noise", NoiseColor::White, SAMPLING_RATE / 8.0, 1.0);
    assert_ne!(render::<1>(&mut noise), [0.0]);
    noise.set_parameter(Parameter::Density(0.0));
    assert_eq!(render::<3>(&mut noise), [0.0; 3]);
    noise.set_parameter(Parameter::parse_pair("density", "0.25").unwrap());
    let output = render::<4096>(&mut noise);
    assert_eq!(output[..4], [0.0; 4]);
    let updates = output[4..].chunks_exact(8);
    assert!(updates.clone().all(|chunk| chunk == [chunk[0]; 8]));
    let nonzero = updates.filter(|chunk| chunk[0] != 0.0).count();
    assert!((70..=190).contains(&nonzero));
}

#[test]
fn toml_validates_noise_parameters_and_loads_the_example() {
    let base = "kind = \"noise\"\nname = \"Noise1\"\n";
    let config = ModuleConfig::from_toml(base).unwrap();
    assert!(matches!(config, ModuleConfig::Noise {
        color: NoiseColor::White, rate: SAMPLING_RATE, density: 1.0, ..
    }));
    for setting in ["color = \"blue\"", "rate = 0.01", "rate = 48001", "rate = nan", "density = -0.1", "density = 1.1"] {
        assert!(ModuleConfig::from_toml(&format!("{base}{setting}")).is_err(), "{setting}");
    }
    assert!(Parameter::parse_pair("rate", "0").is_err());
    assert!(Parameter::parse_pair("density", "1.1").is_err());

    let patch = include_str!("../docs/noise.toml");
    let mut synth = Synthesizer::from_toml_str_offline(patch).unwrap();
    assert!(synth.render_block(64).iter().any(|sample| *sample != 0.0));

    let invalid = format!("{patch}\n[[connections]]\nmodule = \"Noise1\"\noutput = 2\ninputs = {{ audio_in = 1 }}");
    assert!(Synthesizer::from_toml_str_offline(&invalid).is_err());
}
