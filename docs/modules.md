# Sound Modules

Each module writes one block of audio or modulation samples. A patch connects blocks through `Input` ports and sends scalar controls to named modules through `RtMessage` and `Parameter`. See [the module interface](../src/modules/module.rs) and [the parameter definitions](../src/modules/parameter.rs).

## Implemented modules

| Module | Output | Input ports | Message parameters                                  |
| --- | --- | --- |-----------------------------------------------------|
| [`Oscillator`](../src/modules/oscillator.rs) | Single-voice sine, square, triangle, or sawtooth | Optional `Frequency` for pitch modulation | `Frequency`, `FrequencyRatio`, `Gate`, `Waveform`   |
| [`UnisonOscillator`](../src/modules/unison_oscillator.rs) | Audio from a bank of oscillators with shared pitch, gate, and waveform controls | Optional `Frequency` for pitch modulation | `Frequency`, `Gate`, `Waveform`, `Voices`, `Detune` |
| [`OscillatorBank`](../src/modules/oscillator_bank.rs) | Average of independently tuned voices sharing one waveform | Optional `Frequency` and numbered `ChannelGain` ports | `Frequency`, `FrequencyRatio`, `Gate`, `Waveform`, `ChannelGain`, `Interval` |
| [`LFO`](../src/modules/lfo.rs) | Low-frequency waveform for modulation | None | `Frequency`, `Depth`, `Gate`                        |
| [`Noise`](../src/modules/noise.rs) | White, pink, or brown noise held between updates | None | `NoiseColor`, `Rate`, `Density` |
| [`Envelope`](../src/modules/envelope.rs) | AD, AR, ADSR, or ADSR with a timed sustain ramp | None | `Gate`, `EnvelopeMode`, `Attack`, `Decay`, `Release`, `SustainLevel`. Timed sustain also accepts `DecayLevel` and `SustainTime`. |
| [`LowPassFilter`](../src/modules/filters.rs#L38) | First-order low-pass filtered audio | Required `AudioIn`, optional `Frequency` for cutoff modulation | `Frequency`, `Depth`                                |
| [`BiquadFilter`](../src/modules/filters.rs) | Second-order low-pass, high-pass, or band-pass filtered audio | Required `AudioIn`, optional `Frequency` for cutoff modulation | `FilterMode`, `Frequency`, `Depth`, `Resonance` |
| [`Chorus`](../src/modules/chorus.rs) | Dry audio mixed with a modulated delay | Required `AudioIn`, optional `Frequency` for an external modulation signal | `Frequency`, `Depth`, `Mix`                         |
| [`Distortion`](../src/modules/distortion.rs) | Hard or soft clipping blended with dry audio | Required `AudioIn` | `DistortionMode`, `Drive`, `Mix` |
| [`Freeverb`](../src/modules/freeverb.rs) | Dry audio mixed with mono reverb | Required `AudioIn` | `RoomSize`, `Damping`, `Mix` |
| [`Mixer`](../src/modules/mixer.rs) | Sum of connected channels, each scaled by its own gain (default `1.0`) | Numbered `MixerChannel` ports (`audio_in_1`, `audio_in_2`, etc. in TOML) | `ChannelGain` (`gain_1`, `gain_2`, etc. in patch messages) |
| [`VCA`](../src/modules/vca.rs) | Audio scaled by gain | Required `AudioIn`, optional `Gain` for per-sample gain | `Gain`                                              |

## Parameter behavior

- **Oscillators.** `Frequency` sets pitch in Hz. Each unit of the `Frequency` input shifts pitch by one octave. In TOML, both oscillator types accept either `frequency = 440.0` or `note = "A4"` and default to 440 Hz. The `oscillator` semitone offset, `frequency_ratio`, defaults to `0.0`. A `unison_oscillator` applies the configured `waveform` to every voice and defaults to sine.
- **Oscillator bank.** Set `kind = "oscillator_bank"`. Give a base `frequency` or `note` and an `intervals` array in semitones, or give a `notes` array and use the first note as the base. The bank size is fixed. `FrequencyRatio` transposes the whole bank, and `interval_1`, `interval_2`, and so on change individual intervals. An optional `gains` table must specify every channel from `gain_1` through the final voice. Each matching sample input multiplies that channel's gain. Both gains default to unity, and the sum is divided by the fixed voice count. See [Metallic Bank](metallic_bank.toml) and [Harmonic Drone](harmonic_drone.toml).
- **Modulation sources.** 
  - The LFO outputs zero with its gate closed and its waveform scaled by `Depth` with its gate open. `new` uses sine, and `from_attrs` accepts an explicit waveform. 
  - Set `kind = "envelope"` and choose a case-insensitive `mode`. All modes require `attack_time`. Use `mode = "ad"` with `decay_time` for a one-shot decay, or `mode = "ar"` with `release_time` to hold at full level until gate-off.
  - Use `mode = "adsr"` with `decay_time`, `sustain_level`, and `release_time` for a held sustain. Use `mode = "extended_adsr"` and add `decay_level` and `sustain_time` for a timed sustain ramp.
  - Envelope message durations are in seconds and levels are clamped to `0–1`. Changes to an active ramp take effect from its current level. Text messages accept duration names such as `attack` or `attack_time`.
  - The `envelope_mode` message accepts the same names as TOML. Changing modes starts the attack from the current level if the gate is open. In AD mode, `Release` sets the decay duration.
- **Filters.** `cutoff` sets the base cutoff in Hz. With a modulation input connected, both filters multiply the cutoff by `2^(Depth × input)` per sample. A `biquad_filter` accepts `cutoff` in Hz and `mode` set to `"lowpass"` (default), `"highpass"`, or `"bandpass"`. The same names work with the `filter_mode` message. `Resonance` sets Q in all three modes. Band-pass has unity gain at its center frequency.
- **Noise.** Use `kind = "noise"` and choose `color = "white"`, `"pink"`, or `"brown"`. White noise uses a uniform distribution. Pink noise blends three one-pole filters with spaced cutoffs, and brown noise uses a leaky integrator. Both approximations run at the update rate and have bounded state. The defaults are white, one update per sample, and full density. Set `rate` from 0.1 Hz to the sample rate and `density` from 0 to 1. Each update holds its value until the next update. Density sets the probability of a nonzero update, with zero muting the output immediately. Text messages use `noise_color`, `rate`, and `density`. See [the noise patch](noise.toml).
- **Distortion.** Use `kind = "distortion"` with `mode = "soft_clip"` (default) or `mode = "hard_clip"`. The optional `drive` and `mix` both default to `1.0`. Drive is clamped to nonnegative values, and mix ranges from `0` for dry to `1` for clipped audio. The `distortion_mode` message accepts the same names as TOML.
- **Chorus and gain.** Chorus uses an internal sine to modulate delay time when no external modulation is connected. Its `Frequency` message sets the internal sine rate in Hz. `Mix` ranges from `0` for dry to `1` for delayed. The VCA multiplies its audio input by the base `Gain` and, when connected, by the `Gain` input sample.

## Creating a patch

When editing a patch, register modules before adding connections. Add each producer before its consumers and give each consumer an output buffer index greater than all of its input buffer indices. The final step supplies the audio output. See [the synthesis engine](../src/synthesizer.rs).
