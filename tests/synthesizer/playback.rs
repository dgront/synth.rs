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

#[test]
fn patch_activity_reports_sequencer_gate_and_post_gain_mixer_peaks() {
    let patch = r#"
        [[modules]]
        kind = "sequencer"
        name = "Seq"
        bpm = 120
        steps_per_beat = 1
        frequency_targets = []
        gate_targets = []
        steps = [{ note = "A4", gate = 1.0 }, { note = "A4", gate = 0.0 }]

        [[modules]]
        kind = "oscillator"
        name = "Osc"
        frequency = 0
        waveform = "sawtooth"
        bandlimited = false
        gate = true

        [[modules]]
        kind = "mixer"
        name = "Mix"
        gains = { audio_in_3 = 0.5, audio_in_7 = 0.25 }

        [[connections]]
        module = "Seq"
        output = 0

        [[connections]]
        module = "Osc"
        output = 1

        [[connections]]
        module = "Mix"
        inputs = { audio_in_3 = 1, audio_in_9 = 1 }
        output = 2
    "#;
    let mut synth = Synthesizer::from_toml_str_offline(patch).unwrap();
    let activity = synth.activity();
    let seq = &activity.sequencers["Seq"];
    let mix = &activity.mixers["Mix"];
    assert_eq!(seq.read(), None);
    assert_eq!(mix.levels().collect::<HashMap<_, _>>(), HashMap::from([(3, 0.0), (7, 0.0), (9, 0.0)]));

    assert_eq!(synth.render_block(1), [-1.5]);
    assert_eq!(seq.read(), Some((0, true)));
    assert_eq!(mix.levels().collect::<HashMap<_, _>>(), HashMap::from([(3, 0.5), (7, 0.0), (9, 1.0)]));

    synth.send_message(RtMessage::new("Mix", Parameter::ChannelGain(3, 0.0)));
    synth.send_message(RtMessage::new("Osc", Parameter::Gate(false)));
    synth.send_message(RtMessage::new("Seq", Parameter::StepEnabled(0, false)));
    assert_eq!(synth.render_block(1), [0.0]);
    assert_eq!(seq.read(), Some((1, false)));
    assert_eq!(mix.levels().collect::<HashMap<_, _>>(), HashMap::from([(3, 0.45), (7, 0.0), (9, 0.90)]));

    synth.send_message(RtMessage::new("Seq", Parameter::StepEnabled(1, false)));
    synth.render_block(1);
    assert_eq!(seq.read(), None);
}
