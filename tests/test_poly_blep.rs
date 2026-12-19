use std::collections::HashMap;
use std::path::Path;

use synth::modules::{calculate_frequency, load_modules, Input, Module, ModuleConfig, Parameter};
use synth::settings::SAMPLING_RATE;
use synth::sound::SoundWave;

fn oscillator(waveform: SoundWave, frequency: f64, bandlimited: bool) -> Box<dyn Module> {
    ModuleConfig::Oscillator {
        name: "Oscillator".into(),
        frequency,
        frequency_ratio: 0.0,
        gate: true,
        waveform,
        bandlimited,
    }
    .build()
    .unwrap()
}

fn render<const N: usize>(module: &mut dyn Module, modulation: Option<&[f32]>) -> [f32; N] {
    let inputs = modulation.map(|samples| HashMap::from([(Input::Frequency, samples)]));
    let mut output = [0.0; N];
    module.sample(&inputs.unwrap_or_default(), &mut output);
    output
}

#[test]
fn sine_ignores_bandlimiting() {
    let mut naive = oscillator(SoundWave::Sine, 440.0, false);
    let mut bandlimited = oscillator(SoundWave::Sine, 440.0, true);
    assert_eq!(render::<16>(&mut *naive, None), render::<16>(&mut *bandlimited, None));

    let modulation = [0.0, 0.5, -0.5, 1.0];
    assert_eq!(
        render::<4>(&mut *naive, Some(&modulation)),
        render::<4>(&mut *bandlimited, Some(&modulation))
    );
}

#[test]
fn disabled_bandlimiting_matches_legacy_samples() {
    let frequency = SAMPLING_RATE / 8.0;
    let mut saw = oscillator(SoundWave::Sawtooth, frequency, false);
    let mut square = oscillator(SoundWave::Square, frequency, false);
    let mut triangle = oscillator(SoundWave::Triangle, frequency, false);

    assert_eq!(render::<8>(&mut *saw, None), [-1.0, -0.75, -0.5, -0.25, 0.0, 0.25, 0.5, 0.75]);
    assert_eq!(render::<8>(&mut *square, None), [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0]);
    assert_eq!(render::<8>(&mut *triangle, None), [-1.0, -0.5, 0.0, 0.5, 1.0, 0.5, 0.0, -0.5]);

    let mut high_saw = oscillator(SoundWave::Sawtooth, SAMPLING_RATE * 1.5, false);
    assert_eq!(render::<3>(&mut *high_saw, None), [-1.0, 0.0, 1.0]);
}

#[test]
fn corrections_smooth_both_sides_of_each_discontinuity() {
    let frequency = SAMPLING_RATE * 3.0 / 16.0;
    let mut saw = oscillator(SoundWave::Sawtooth, frequency, true);
    let mut naive_saw = oscillator(SoundWave::Sawtooth, frequency, false);
    let bandlimited = render::<7>(&mut *saw, None);
    let naive = render::<7>(&mut *naive_saw, None);
    assert_eq!(bandlimited[0], 0.0);
    assert!(bandlimited[5] < naive[5]);
    assert!(bandlimited[6] > naive[6]);

    let mut square = oscillator(SoundWave::Square, frequency, true);
    let output = render::<7>(&mut *square, None);
    assert_eq!(output[0], 0.0);
    assert!(output[2] < 1.0 && output[3] > -1.0);
    assert!(output[5] > -1.0 && output[6] < 1.0);
}

#[test]
fn invalid_or_zero_increments_hold_phase_without_correction() {
    for (wave, expected) in [
        (SoundWave::Sawtooth, -1.0), (SoundWave::Square, 1.0), (SoundWave::Triangle, -1.0),
    ] {
        for frequency in [0.0, -1.0, SAMPLING_RATE / 2.0, f64::INFINITY, f64::NAN] {
            let mut module = oscillator(wave, frequency, true);
            assert_eq!(render::<4>(&mut *module, None), [expected; 4]);
        }
    }

    let mut saw = oscillator(SoundWave::Sawtooth, SAMPLING_RATE / 8.0, true);
    let modulation = [0.0, f32::NAN, f32::INFINITY, 2.0, 0.0, 0.0];
    assert_eq!(
        render::<6>(&mut *saw, Some(&modulation)),
        [0.0, -0.75, -0.75, -0.75, -0.75, -0.5]
    );

    let mut switched = oscillator(SoundWave::Sine, f64::INFINITY, true);
    render::<1>(&mut *switched, None);
    switched.set_parameter(Parameter::Waveform(SoundWave::Square));
    switched.set_parameter(Parameter::Frequency(SAMPLING_RATE / 8.0));
    assert_eq!(render::<2>(&mut *switched, None), [0.0, 1.0]);
}

#[test]
fn triangle_bandlimiting_rounds_peaks_and_troughs() {
    let mut triangle = oscillator(SoundWave::Triangle, SAMPLING_RATE / 8.0, true);
    let rounded = 5.0 / 6.0;
    assert_eq!(
        render::<9>(&mut *triangle, None),
        [-rounded, -0.5, 0.0, 0.5, rounded, 0.5, 0.0, -0.5, -rounded]
    );
}

#[test]
fn triangle_correction_uses_the_current_modulated_increment() {
    let mut triangle = oscillator(SoundWave::Triangle, SAMPLING_RATE / 8.0, true);
    let modulation = [0.0, 1.0, 0.0];
    assert_eq!(render::<3>(&mut *triangle, Some(&modulation)), [-5.0 / 6.0, -11.0 / 24.0, 0.5]);
}

#[test]
fn modulation_sets_blep_width_for_the_current_sample() {
    let mut saw = oscillator(SoundWave::Sawtooth, SAMPLING_RATE / 8.0, true);
    let modulation = [0.0, 1.0, 0.0];

    assert_eq!(render::<3>(&mut *saw, Some(&modulation)), [0.0, -0.5, -0.25]);
}

#[test]
fn phase_is_continuous_across_render_calls() {
    let frequency = SAMPLING_RATE * 3.0 / 16.0;
    let mut whole = oscillator(SoundWave::Square, frequency, true);
    let mut split = oscillator(SoundWave::Square, frequency, true);
    let modulation = [0.0, 0.5, -0.5, 1.0, 0.0, -1.0, 0.0];

    let all = render::<7>(&mut *whole, Some(&modulation));
    let first = render::<3>(&mut *split, Some(&modulation[..3]));
    let second = render::<4>(&mut *split, Some(&modulation[3..]));
    assert_eq!(all[..3], first);
    assert_eq!(all[3..], second);
}

#[test]
fn both_oscillator_configs_default_to_bandlimited_and_allow_opt_out() {
    let regular = r#"
        kind = "oscillator"
        name = "Oscillator"
        frequency = 440
        frequency_ratio = 0
        gate = true
        waveform = "sawtooth"
    "#;
    let unison = r#"
        kind = "unison_oscillator"
        name = "Unison"
        n_voices = 2
        detune_fraction = 0.5
        gate = true
    "#;
    for section in [regular, unison] {
        for (setting, first_sample) in [("", 0.0), ("true", 0.0), ("false", -1.0)] {
            let source = if setting.is_empty() {
                section.to_owned()
            } else {
                format!("{section}\nbandlimited = {setting}")
            };
            let mut module = ModuleConfig::from_toml(&source).unwrap().build().unwrap();
            module.set_parameter(Parameter::Waveform(SoundWave::Sawtooth));
            assert_eq!(render::<1>(&mut *module, None), [first_sample]);
        }
        assert!(ModuleConfig::from_toml(&format!("{section}\nbandlimited = 1")).is_err());
    }
}

#[test]
fn detuned_voices_use_their_own_modulated_increments() {
    let base = SAMPLING_RATE / 8.0;
    let mut unison = ModuleConfig::UnisonOscillator {
        name: "Unison".into(),
        n_voices: 2,
        detune_fraction: 0.5,
        gate: true,
        bandlimited: true,
    }
    .build()
    .unwrap();
    unison.set_parameter(Parameter::Waveform(SoundWave::Sawtooth));
    unison.set_parameter(Parameter::Frequency(base));

    let mut low = oscillator(SoundWave::Sawtooth, calculate_frequency(base, 1.0, -0.5), true);
    let mut high = oscillator(SoundWave::Sawtooth, calculate_frequency(base, 1.0, 0.5), true);
    let modulation = [0.0, 1.0, 0.0, 0.5, 0.0, -1.0, 1.0, 0.0];
    let low = render::<8>(&mut *low, Some(&modulation));
    let high = render::<8>(&mut *high, Some(&modulation));
    let mixed = render::<8>(&mut *unison, Some(&modulation));

    assert_ne!(low, high);
    for ((mixed, low), high) in mixed.into_iter().zip(low).zip(high) {
        assert_eq!(mixed, (low + high) / 2.0);
    }
}

#[test]
fn existing_patch_configs_still_load() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in ["docs/dreamscape.toml", "docs/midnight_pulse.toml", "docs/retro_synth_bass.toml"] {
        let configs = load_modules(&root.join(path)).unwrap();
        for config in configs {
            config.build().unwrap();
        }
    }
}
