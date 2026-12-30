use std::collections::HashMap;
use std::sync::Arc;

use crate::modules::{Input, Module, Parameter};
use crate::playback_state::MixerActivity;

/// Sums connected audio channels with an independent gain for each jack.
pub struct Mixer {
    name: String,
    gains: HashMap<usize, f32>,
    activity: Arc<MixerActivity>,
}

impl Mixer {
    /// Creates a mixer with unity gain on every channel.
    pub fn new(name: impl Into<String>) -> Self {
        Self::from_attrs(name, HashMap::new(), Arc::default())
    }

    pub(super) fn from_attrs(name: impl Into<String>, mut gains: HashMap<usize, f32>, activity: Arc<MixerActivity>) -> Self {
        gains.retain(|&channel, gain| channel > 0 && gain.is_finite());
        Self { name: name.into(), gains, activity }
    }
}

impl Module for Mixer {
    fn name(&self) -> &str {
        &self.name
    }

    fn set_parameter(&mut self, value: Parameter) {
        if let Parameter::ChannelGain(channel, gain) = value {
            let gain = gain as f32;
            if channel > 0 && gain.is_finite() {
                self.gains.insert(channel, gain);
            }
        }
    }

    fn sample(&mut self, inputs: &HashMap<Input, &[f32]>, output: &mut [f32]) {
        output.fill(0.0);
        for (&port, samples) in inputs {
            let Input::MixerChannel(channel) = port else {
                continue;
            };
            let gain = self.gains.get(&channel).copied().unwrap_or(1.0);
            assert_eq!(samples.len(), output.len());
            let mut peak = 0.0f32;
            for (mixed, &sample) in output.iter_mut().zip(samples.iter()) {
                let weighted = sample * gain;
                *mixed += weighted;
                peak = peak.max(weighted.abs());
            }
            self.activity.publish_peak(channel, peak);
        }
        for channel in self.activity.channels() {
            if !inputs.contains_key(&Input::MixerChannel(channel)) {
                self.activity.publish_peak(channel, 0.0);
            }
        }
    }
}
