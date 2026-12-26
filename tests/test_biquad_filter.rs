use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::mpsc::sync_channel;

use synth::modules::{BiquadFilter, FilterMode, Input, Module, ModuleConfig, Parameter, RtMessage};
use synth::settings::SAMPLING_RATE;

const MODES: [FilterMode; 3] = [FilterMode::LowPass, FilterMode::HighPass, FilterMode::BandPass];

#[test]
fn omitted_mode_matches_the_legacy_lowpass_impulse_response() {
    let source = "kind = \"biquad_filter\"\nname = \"Filter\"\ncutoff = 650\nresonance = 0.85\ndepth = 1\n";
    let config = ModuleConfig::from_toml(source).unwrap();
    assert!(matches!(config, ModuleConfig::BiquadFilter { mode: FilterMode::LowPass, cutoff: 650.0, .. }));
    let (sender, _receiver) = sync_channel(1);
    let mut filter = config.build(sender).unwrap();

    let mut impulse = [0.0; 128];
    impulse[0] = 1.0;
    let mut output = [0.0; 128];
    filter.sample(&HashMap::from([(Input::AudioIn, impulse.as_slice())]), &mut output);

    let (sin, cos) = (TAU * 650.0 / SAMPLING_RATE).sin_cos();
    let alpha = sin / (2.0 * 0.85);
    let a0 = 1.0 + alpha;
    let b0 = ((1.0 - cos) / (2.0 * a0)) as f32;
    let b1 = ((1.0 - cos) / a0) as f32;
    let a1 = (-2.0 * cos / a0) as f32;
    let a2 = ((1.0 - alpha) / a0) as f32;
    let (mut z1, mut z2) = (0.0, 0.0);
    let expected = impulse.map(|x| {
        let y = b0 * x + z1;
        z1 = b1 * x - a1 * y + z2;
        z2 = b0 * x - a2 * y;
        y
    });
    assert_eq!(output, expected);
}

#[test]
fn modes_pass_the_expected_frequencies() {
    let gain = |mode, frequency: f64| {
        let mut filter = BiquadFilter::from_attrs("Filter", 2400.0, 1.0, 0.0, mode);
        let mut tone = std::array::from_fn::<_, 4800, _>(|index| {
            (TAU * frequency * index as f64 / SAMPLING_RATE).sin() as f32
        });
        filter.apply(&mut tone);
        let tail = &tone[2400..];
        (2.0 * tail.iter().map(|sample| sample * sample).sum::<f32>() / tail.len() as f32).sqrt()
    };

    assert!(gain(FilterMode::LowPass, 240.0) > 0.95);
    assert!(gain(FilterMode::LowPass, 12_000.0) < 0.05);
    assert!(gain(FilterMode::HighPass, 240.0) < 0.02);
    assert!(gain(FilterMode::HighPass, 12_000.0) > 0.95);
    assert!(gain(FilterMode::BandPass, 240.0) < 0.11);
    assert!((gain(FilterMode::BandPass, 2400.0) - 1.0).abs() < 0.001);
    assert!(gain(FilterMode::BandPass, 12_000.0) < 0.17);
}

#[test]
fn mode_is_configurable_and_switches_on_a_live_module() {
    let source = "kind = \"biquad_filter\"\nname = \"Filter\"\ncutoff = 2500\nresonance = 2\ndepth = 1\n";
    let config = ModuleConfig::from_toml(&format!("{source}mode = \"bandpass\"")).unwrap();
    assert!(matches!(config, ModuleConfig::BiquadFilter { mode: FilterMode::BandPass, cutoff: 2500.0, .. }));
    assert!(ModuleConfig::from_toml(&format!("{source}mode = \"invalid\"")).is_err());
    let (sender, _receiver) = sync_channel(1);
    let mut filter = config.build(sender).unwrap();

    let input = [1.0; 1024];
    let inputs = HashMap::from([(Input::AudioIn, input.as_slice())]);
    let mut output = [0.0; 1024];
    for (mode, steady) in [("lowpass", 1.0), ("highpass", 0.0), ("bandpass", 0.0)] {
        let message = RtMessage::new("Filter", Parameter::parse_pair("filter_mode", mode).unwrap());
        assert_eq!(message.receiver_module, filter.name());
        filter.set_parameter(message.value);
        filter.sample(&inputs, &mut output);
        assert!((output[1023] - steady).abs() < 0.001);
    }
}

#[test]
fn cutoff_modulation_matches_doubled_cutoff_in_each_mode() {
    let mut impulse = [0.0; 256];
    impulse[0] = 1.0;
    let modulation = [0.5; 256];
    let inputs = HashMap::from([(Input::AudioIn, impulse.as_slice()), (Input::Frequency, modulation.as_slice())]);
    for mode in MODES {
        let mut filter = BiquadFilter::from_attrs("Modulated", 1200.0, 1.0, 1.0, mode);
        filter.set_parameter(Parameter::Depth(2.0));
        filter.set_parameter(Parameter::Resonance(2.0));
        let mut actual = [0.0; 256];
        filter.sample(&inputs, &mut actual);

        let mut expected = impulse;
        BiquadFilter::from_attrs("Fixed", 2400.0, 2.0, 0.0, mode).apply(&mut expected);
        assert_eq!(actual, expected);
    }
}

#[test]
fn responses_stay_finite_at_cutoff_and_resonance_extremes() {
    for mode in MODES {
        for q in [0.1, 10.0] {
            for modulation in [-8.0, 0.0, 8.0] {
                let mut filter = BiquadFilter::from_attrs("Filter", 1000.0, q, 4.0, mode);
                let mut output = [0.0; 4096];
                output[0] = 1.0;
                filter.apply_modulated(&[modulation; 4096], &mut output);
                assert!(output.iter().all(|sample| sample.is_finite() && sample.abs() <= 2.0));
            }
        }
    }
}
