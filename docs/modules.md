# Sound Modules

Each module writes one block of audio or modulation samples. A patch connects blocks through `Input` ports and sends scalar controls to named modules through `RtMessage` and `Parameter`. See [the module interface](../src/modules/module.rs) and [the parameter definitions](../src/modules/parameter.rs).

## Implemented modules

| Module | Output | Input ports | Message parameters                                  |
| --- | --- | --- |-----------------------------------------------------|
| [`Oscillator`](../src/modules/oscillator.rs) | Single-voice sine, square, triangle, or sawtooth | Optional `Frequency` for pitch modulation | `Frequency`, `FrequencyRatio`, `Gate`, `Waveform`   |
| [`UnisonOscillator`](../src/modules/unison_oscillator.rs) | Audio from a bank of oscillators with shared pitch, gate, and waveform controls | Optional `Frequency` for pitch modulation | `Frequency`, `Gate`, `Waveform`, `Voices`, `Detune` |
| [`LFO`](../src/modules/lfo.rs) | Low-frequency waveform for modulation | None | `Frequency`, `Depth`, `Gate`                        |
| [`ExtendedADSREnvelope`](../src/modules/envelope.rs) | ADSR envelope with a timed sustain ramp | None | `Gate`, `Attack`, `Decay`, `DecayLevel`, `SustainTime`, `SustainLevel`, `Release` |
| [`ADEnvelope`](../src/modules/envelope.rs) | One-shot attack and decay to zero | None | `Gate(true)`, `Attack`, `Decay`, `Release` (alias for `Decay`), `EnvelopeMode` |
| [`AREnvelope`](../src/modules/envelope.rs) | Attack, hold at full level, and release | None | `Gate`, `Attack`, `Release`, `EnvelopeMode` |
| [`ADSREnvelope`](../src/modules/envelope.rs) | Attack, decay to a held level, and release | None | `Gate`, `Attack`, `Decay`, `SustainLevel`, `Release` |
| [`LowPassFilter`](../src/modules/filters.rs#L38) | First-order low-pass filtered audio | Required `AudioIn`, optional `Frequency` for cutoff modulation | `Frequency`, `Depth`                                |
| [`BiquadFilter`](../src/modules/filters.rs#L108) | Second-order low-pass filtered audio with adjustable resonance | Required `AudioIn`, optional `Frequency` for cutoff modulation | `Frequency`, `Depth`, `Resonance`                   |
| [`Chorus`](../src/modules/chorus.rs) | Dry audio mixed with a modulated delay | Required `AudioIn`, optional `Frequency` for an external modulation signal | `Frequency`, `Depth`, `Mix`                         |
| [`Freeverb`](../src/modules/freeverb.rs) | Dry audio mixed with mono reverb | Required `AudioIn` | `RoomSize`, `Damping`, `Mix` |
| [`Mixer`](../src/modules/mixer.rs) | Sum of connected channels, each scaled by its own gain (default `1.0`) | Numbered `MixerChannel` ports (`audio_in_1`, `audio_in_2`, etc. in TOML) | `ChannelGain` (`gain_1`, `gain_2`, etc. in patch messages) |
| [`VCA`](../src/modules/vca.rs) | Audio scaled by gain | Required `AudioIn`, optional `Gain` for per-sample gain | `Gain`                                              |

## Parameter behavior

- **Oscillators.** `Frequency` sets pitch in Hz. Each unit of the `Frequency` input shifts pitch by one octave. In TOML, both oscillator types accept either `frequency = 440.0` or `note = "A4"` and default to 440 Hz. The `oscillator` semitone offset, `frequency_ratio`, defaults to `0.0`. A `unison_oscillator` applies the configured `waveform` to every voice and defaults to sine.
- **Modulation sources.** 
  - The LFO outputs zero with its gate closed and its waveform scaled by `Depth` with its gate open. `new` uses sine, and `from_attrs` accepts an explicit waveform. 
  - Use `ad_envelope` for one-shot attack and decay, `ar_envelope` for attack and release, or `adsr_envelope` for a held sustain. Classical ADSR takes `attack_time`, `decay_time`, `sustain_level`, and `release_time`.
  - Use `extended_adsr_envelope` for a timed sustain ramp. It takes the four ADSR settings plus `decay_level` and `sustain_time`. For an older patch using those two fields with `adsr_envelope`, change its kind to preserve the timed ramp or remove both fields to use classical ADSR.
  - Envelope message durations are in seconds and levels are clamped to `0–1`. Changes to an active ramp take effect from its current level. Text messages accept duration names such as `attack` or `attack_time`.
- **Filters.** `Frequency` sets the base cutoff in Hz. With a modulation input connected, both filters multiply the cutoff by `2^(Depth × input)` per sample. The biquad also accepts `Resonance` as its Q value.
- **Chorus and gain.** Chorus uses an internal sine to modulate delay time when no external modulation is connected. Its `Frequency` message sets the internal sine rate in Hz. `Mix` ranges from `0` for dry to `1` for delayed. The VCA multiplies its audio input by the base `Gain` and, when connected, by the `Gain` input sample.

## Creating a patch

When editing a patch, register modules before adding connections. Add each producer before its consumers and give each consumer an output buffer index greater than all of its input buffer indices. The final step supplies the audio output. See [the synthesis engine](../src/synthesizer.rs).
