use crate::modules::Parameter;

use super::*;

#[test]
fn paused_blocks_are_silent_and_resume_at_the_same_sample() {
    let patch = r#"
        [[modules]]
        kind = "oscillator"
        name = "Osc"
        frequency = 440
        waveform = "sine"
        gate = true

        [[connections]]
        module = "Osc"
        output = 0
    "#;
    let mut synth = Synthesizer::from_toml_str_offline(patch).unwrap();
    let mut reference = Synthesizer::from_toml_str_offline(patch).unwrap();
    let mut block = [0.0; BUFFER_FRAMES * CHANNELS];
    let mut expected = block;
    synth.fill_playback_block(&mut block, false);
    reference.fill_playback_block(&mut expected, false);
    assert_eq!(block, expected);

    synth.send_message(RtMessage::new("Osc", Parameter::Frequency(880.0)));
    for _ in 0..3 {
        synth.fill_playback_block(&mut block, true);
        assert_eq!(block, [0.0; BUFFER_FRAMES * CHANNELS]);
    }
    assert_eq!(synth.frame, BUFFER_FRAMES as u64);
    assert!(synth.rx.try_recv().is_err());

    reference.send_message(RtMessage::new("Osc", Parameter::Frequency(880.0)));
    reference.fill_playback_block(&mut expected, false);
    synth.fill_playback_block(&mut block, false);
    assert_eq!(block, expected);
}
