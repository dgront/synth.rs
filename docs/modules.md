# Sound Modules

Each module writes one block of audio or modulation samples. A patch connects blocks through `Input` ports and sends scalar controls to named modules through `RtMessage` and `Parameter`. The input and message types are defined in [the module interface](../src/modules/module.rs).

## Implemented modules

| Module | Output | Input ports | Message parameters                                  |
| --- | --- | --- |-----------------------------------------------------|
| [`Oscillator`](../src/modules/oscillator.rs) | Single-voice sine, square, triangle, or sawtooth | Optional `Frequency` for pitch modulation | `Frequency`, `FrequencyRatio`, `Gate`, `Waveform`   |
| [`UnisonOscillator`](../src/modules/unison_oscillator.rs) | Audio from a bank of oscillators with shared pitch, gate, and waveform controls | Optional `Frequency` for pitch modulation | `Frequency`, `Gate`, `Waveform`, `Voices`, `Detune` |
| [`LFO`](../src/modules/lfo.rs) | Low-frequency waveform for modulation | None | `Frequency`, `Depth`, `Gate`                        |
| [`ADSREnvelope`](../src/modules/envelope.rs) | Attack, decay, sustain, and release control signal | None | `Gate`                                              |
| [`LowPassFilter`](../src/modules/filters.rs#L38) | First-order low-pass filtered audio | Required `AudioIn`, optional `Frequency` for cutoff modulation | `Frequency`, `Depth`                                |
| [`BiquadFilter`](../src/modules/filters.rs#L108) | Second-order low-pass filtered audio with adjustable resonance | Required `AudioIn`, optional `Frequency` for cutoff modulation | `Frequency`, `Depth`, `Resonance`                   |
| [`Chorus`](../src/modules/chorus.rs) | Dry audio mixed with a modulated delay | Required `AudioIn`, optional `Frequency` for an external modulation signal | `Frequency`, `Depth`, `Mix`                         |
| [`VCA`](../src/modules/vca.rs) | Audio scaled by gain | Required `AudioIn`, optional `Gain` for per-sample gain | `Gain`                                              |

## Parameter behavior

- **Oscillators.** `Frequency` sets pitch in Hz. Each unit of the `Frequency` input shifts pitch by one octave. In addition, `Oscillator` applies `FrequencyRatio` as a semitone offset. `UnisonOscillator` sets voice count and detune spread at construction. 
- **Modulation sources.** The LFO outputs zero with its gate closed and its waveform scaled by `Depth` with its gate open. `new` uses sine, and `from_attrs` accepts an explicit waveform. The envelope's constructor sets stage durations in seconds and decay and sustain levels. A gate-on message starts or retriggers it, and gate-off requests release. The sustain stage has a fixed duration and advances to release when it expires.
- **Filters.** `Frequency` sets the base cutoff in Hz. With a modulation input connected, both filters multiply the cutoff by `2^(Depth × input)` per sample. The biquad also accepts `Resonance` as its Q value.
- **Chorus and gain.** Chorus uses an internal sine to modulate delay time when no external modulation is connected. Its `Frequency` message sets the internal sine rate in Hz. `Mix` ranges from `0` for dry to `1` for delayed. The VCA multiplies its audio input by the base `Gain` and, when connected, by the `Gain` input sample.

## Creating a patch

When editing a patch, register modules before adding connections. Add each producer before its consumers and give each consumer an output buffer index greater than all of its input buffer indices. The final step supplies the audio output. See [the synthesis engine](../src/synthesizer.rs).
