use std::collections::HashMap;

use super::*;
use synth::modules::{Input, Module, VCA};

#[test]
fn maps_master_volume_to_master_gain() {
    for value in [0.0, 0.4, 1.0] {
        let message = ControlMessage { id: "master-volume".into(), value };
        let mapped = quad_rt_message(message).unwrap();
        assert_eq!(mapped.receiver_module, "master");
        assert!(matches!(mapped.value, Parameter::Gain(gain) if gain == value));
    }
}

#[test]
fn rejects_invalid_master_volume_and_unmapped_controls() {
    for value in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
        let message = ControlMessage { id: "master-volume".into(), value };
        assert!(matches!(quad_rt_message(message), Err(StatusCode::BAD_REQUEST)));
    }
    let message = ControlMessage { id: "voice-1-filter-cutoff".into(), value: 850.0 };
    assert!(matches!(quad_rt_message(message), Err(StatusCode::NOT_FOUND)));
}

#[tokio::test]
async fn master_volume_can_mute_and_restore_audio() {
    let (sender, receiver) = sync_channel(1);
    let mut master = VCA::new("master");
    let input = [1.0, -0.5];
    let inputs = HashMap::from([(Input::AudioIn, input.as_slice())]);
    let mut output = [0.0; 2];

    for gain in [0.0, 0.5] {
        let request = ControlMessage { id: "master-volume".into(), value: gain };
        assert_eq!(quad_control(State(sender.clone()), Json(request)).await, Ok(StatusCode::NO_CONTENT));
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
    let request = || Json(ControlMessage { id: "master-volume".into(), value: 0.5 });
    assert_eq!(quad_control(State(sender.clone()), request()).await, Err(StatusCode::SERVICE_UNAVAILABLE));
    drop(receiver);
    assert_eq!(quad_control(State(sender), request()).await, Err(StatusCode::SERVICE_UNAVAILABLE));
}
