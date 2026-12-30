//! Activity shared by the audio renderer and its observers.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Default)]
pub struct SequencerActivity(AtomicU32);

impl SequencerActivity {
    /// Publishes a zero-based step index and its gate state together.
    pub fn set_step(&self, step: usize, gate: bool) {
        let value = if step < (u32::MAX >> 1) as usize {
            ((step as u32 + 1) << 1) | u32::from(gate)
        } else {
            0
        };
        self.0.store(value, Relaxed);
    }

    /// Returns the current step and gate, or `None` if inactive.
    pub fn read(&self) -> Option<(usize, bool)> {
        let value = self.0.load(Relaxed);
        (value >> 1).checked_sub(1).map(|step| (step as usize, value & 1 != 0))
    }

    /// Marks the sequencer inactive.
    pub fn clear(&self) {
        self.0.store(0, Relaxed);
    }
}

#[derive(Default)]
pub struct MixerActivity {
    levels: HashMap<usize, AtomicU32>,
}

impl MixerActivity {
    pub(crate) fn new(channels: impl IntoIterator<Item = usize>) -> Self {
        let levels = channels.into_iter().map(|channel| (channel, AtomicU32::new(0))).collect();
        Self { levels }
    }

    /// Reads the linear peak levels, keyed by one-based mixer channel number.
    pub fn levels(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.levels.iter().map(|(&channel, level)| (channel, f32::from_bits(level.load(Relaxed))))
    }

    pub(crate) fn publish_peak(&self, channel: usize, peak: f32) {
        if let Some(level) = self.levels.get(&channel) {
            let previous = f32::from_bits(level.load(Relaxed));
            level.store(peak.min(f32::MAX).max(previous * 0.90).to_bits(), Relaxed);
        }
    }

    pub(crate) fn channels(&self) -> impl Iterator<Item = usize> + '_ {
        self.levels.keys().copied()
    }
}

/// Activity sources registered while constructing a patch.
#[derive(Default)]
pub struct PlaybackState {
    pub sequencers: HashMap<String, Arc<SequencerActivity>>,
    pub mixers: HashMap<String, Arc<MixerActivity>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequencer_activity_encodes_steps_and_gate_states() {
        let activity = SequencerActivity::default();
        assert_eq!(activity.read(), None);
        for step in [0, 7, (u32::MAX >> 1) as usize - 1] {
            for gate in [false, true] {
                activity.set_step(step, gate);
                assert_eq!(activity.read(), Some((step, gate)));
            }
        }
        activity.set_step(usize::MAX, true);
        assert_eq!(activity.read(), None);
        activity.set_step(0, true);
        activity.clear();
        assert_eq!(activity.read(), None);
    }
}
