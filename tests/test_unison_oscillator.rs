use std::collections::HashMap;

use synth::modules::{calculate_frequency, Input, Module, Parameter, UnisonOscillator};
use synth::settings::BUFFER_FRAMES;
use synth::sound::SoundWave;

#[test]
fn averages_both_detuned_voices_across_blocks() {
    let mut unison = UnisonOscillator::from_attrs("Unison", 2, 0.5);
    unison.set_parameter(Parameter::Frequency(440.0));
    unison.set_gate(true);

    let low_frequency = calculate_frequency(440.0, 1.0, -0.5);
    let high_frequency = calculate_frequency(440.0, 1.0, 0.5);
    let mut low_phase = 0.0;
    let mut high_phase = 0.0;
    for modulated in [false, true] {
        let mut low = [0.0; BUFFER_FRAMES];
        let mut high = [0.0; BUFFER_FRAMES];
        let mut output = [0.0; BUFFER_FRAMES];

        if modulated {
            let mut modulation = [0.0; BUFFER_FRAMES];
            modulation[BUFFER_FRAMES / 2..].fill(0.5);
            SoundWave::Sine.sample_modulated(&mut low_phase, low_frequency, &modulation, &mut low);
            SoundWave::Sine.sample_modulated(&mut high_phase, high_frequency, &modulation, &mut high);
            unison.sample(&HashMap::from([(Input::Frequency, modulation.as_slice())]), &mut output);
        } else {
            SoundWave::Sine.sample(&mut low_phase, low_frequency, &mut low);
            SoundWave::Sine.sample(&mut high_phase, high_frequency, &mut high);
            unison.sample(&HashMap::new(), &mut output);
        }

        for ((actual, low), high) in output.into_iter().zip(low).zip(high) {
            assert!((actual - (low + high) / 2.0).abs() < 1e-6);
        }
    }
}
