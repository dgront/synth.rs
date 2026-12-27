# Patching Tutorial: From a Sine Wave to Four Voices

A patch describes an instrument: which modules it contains, how their sample
buffers are connected, and which modules receive pitch and gate messages.
This tutorial builds a small subtractive synthesizer step by step, then turns
it into a four-voice instrument playing an original electronic miniature.

Each example links to a complete, standalone TOML patch. Save the linked
files and run them in order to hear what changes at each step.

## Getting started

From the repository root, run a patch with the command-line synthesizer:

```sh
synth docs/patching-tutorial/patch_1a.toml
```

If the executable is not on your PATH, use its local build path instead
(e.g. `./target/release/synth`). The first examples produce continuous
signals, without a volume envelope or master gain control.

### How to read a patch

- Each `[[modules]]` block creates one module with a unique `name` and a
  `kind` that identifies its type. Other fields specify its initial settings.
  The [module reference](../modules.md) lists the available modules and their
  controls.

- Each `[[connections]]` block schedules a module and assigns its output a
  buffer number. The buffer numbers in `inputs` identify earlier outputs,
  not module names. Give every module its own output number.
- A module can feed more than one destination, but each input port receives
  one buffer. Modules must be scheduled after their sample producers.
- The output of the last connection is sent to the audio device. Together,
  the modules and their connections form a signal-processing graph.

There are two distinct kinds of connection:

- **Sample connections** carry audio or modulation buffers. For example, an
  oscillator's samples go into a filter's `audio_in`.
- **Message connections** address modules by name. A sequencer sends pitch
  and gate messages using `frequency_targets` and `gate_targets`, not
  sample-buffer connections. The terminal keyboard works in the same way.

The diagrams show audio wires in blue-gray, modulation wires in teal, and
messages as dashed brown lines. Labels next to the arrows identify
destination ports. The numbered badges identify output buffers. Click a
diagram to open it at full size.

## 1. Monophonic Patches

A monophonic patch plays one independently controlled pitch at a time.
It can use several oscillators to create a richer sound without becoming
polyphonic.

### 1a. A single sine wave

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1a.png" title="Open full-size diagram">
        <img src="images/patch_1a.png" width="260" alt="Signal routing for patch 1a. A single sine wave">
      </a>
    </td>
    <td valign="top" style="border: 0">
      The oscillator generates a continuous D3, approximately 146.83 Hz. Its gate
      is open, so the oscillator starts producing samples immediately. A sine wave
      contains only the fundamental frequency and has a particularly pure sound.
    </td>
  </tr>
</table>

Play [the single-sine patch](patch_1a.toml) to hear a continuous D3 tone.
The complete patch is shown below.

```toml
[[modules]]
name = "Osc"
kind = "oscillator"
frequency = 146.8324
waveform = "sine"
gate = true

[[connections]]
module = "Osc"
output = 0
inputs = {}
```

Change `frequency` to `293.6648` to hear D one octave higher. To specify a
pitch by name, replace the `frequency` line with `note = "D3"` for the
original pitch or `note = "D4"` for the higher one. Try `waveform = "triangle"`
or `"square"` to change the timbre.

### 1b. Unison and detuning

Play [the unison patch](patch_1b.toml) to hear three detuned sawtooths
beat against one another.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1b.png" title="Open full-size diagram">
        <img src="images/patch_1b.png" width="260" alt="Signal routing for patch 1b. Unison and detuning">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Replace the oscillator with a bank of three slightly detuned sawtooth
      oscillators. Keep the same name and the same output connection.
      All three oscillators generate the same waveform type, but their pitches are
      spread around the base frequency. The small differences in frequency create
      slow beating. The sawtooth waveform also contributes a much richer harmonic
      spectrum than the sine wave.
    </td>
  </tr>
</table>

```toml
[[modules]]
name = "Osc"
kind = "unison_oscillator"
n_voices = 3
detune = 0.12
frequency = 146.8324
waveform = "sawtooth"
gate = true
```


The detune spread is in **semitones**: `0.12` is 12 cents. These are three
internal unison voices, not three independently playable musical voices.

### 1c. Subtractive synthesis: a low-pass filter

Lower the cutoff in [the low-pass patch](patch_1c.toml) to hear the
sawtooth darken.

Subtractive synthesis starts with a waveform rich in harmonics, such as a
sawtooth. A filter attenuates some of those harmonics to shape the sound.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1c.png" title="Open full-size diagram">
        <img src="images/patch_1c.png" width="260" alt="Signal routing for patch 1c. Subtractive synthesis: a low-pass filter">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Insert a biquad low-pass filter after the oscillator.
      The filter's `audio_in` reads audio signal from buffer 0. Its own output, buffer 1, now goes to
      the audio device. The cutoff controls the brightness of the sound;
      `resonance` (Q) emphasizes frequencies near the cutoff when raised. There is
      no cutoff modulation in this example.
    </td>
  </tr>
</table>

```toml
[[modules]]
name = "Filter"
kind = "biquad_filter"
cutoff = 650.0
resonance = 0.85
depth = 0.0

[[connections]]
module = "Osc"
output = 0
inputs = {}

[[connections]]
module = "Filter"
output = 1
inputs = { audio_in = 0 }
```



### 1d. Using a keyboard and shaping a note with an AD envelope

Run [the keyboard patch](patch_1d.toml) and enter a note to hear the
AD envelope shape it.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1d.png" title="Open full-size diagram">
        <img src="images/patch_1d.png" width="260" alt="Signal routing for patch 1d. Using a keyboard and shaping a note with an AD envelope">
      </a>
    </td>
    <td valign="top" style="border: 0">
      The previous examples produce a continuous drone. Add an Attack/Decay
      envelope and a voltage-controlled amplifier (VCA) to shape individual notes.
    </td>
  </tr>
</table>

```toml
[[modules]]
name = "Env"
kind = "envelope"
mode = "ad"
attack_time = 0.012
decay_time = 0.18

[[modules]]
name = "VCA"
kind = "vca"
gain = 0.35
```

The full patch places the envelope at buffer 1, the filtered audio at
buffer 2, and the VCA at buffer 3:

```toml
[[connections]]
module = "VCA"
output = 3
inputs = { audio_in = 2, gain = 1 }

[keyboard]
frequency_targets = ["Osc"]
gate_targets = ["Env"]
```

The VCA multiplies the audio samples by the envelope samples and the base
gain. The AD envelope starts at zero, rises to one in 12 ms and falls back
to zero in 180 ms. Gate-off does not interrupt this one-shot envelope.

The AD envelope starts idle, so this patch is silent until you play a note.
With the terminal keyboard, type a note such as `D` and press Enter; submit
a blank line to release the gate. Try several notes, leaving enough time
for the previous envelope to decay before changing pitch.

Notice that the oscillator's gate remains open. The keyboard triggers the
envelope, not the oscillator. This keeps the oscillator free-running and
lets the VCA control when it is audible.

Try a longer `attack_time` for a softer onset or a longer `decay_time` to
let the note ring out.

### 1e. A sequenced riff

Run [the riff patch](patch_1e.toml) to hear the eight-step pattern repeat.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1e.png" title="Open full-size diagram">
        <img src="images/patch_1e.png" width="260" alt="Signal routing for patch 1e. A sequenced riff">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Replace manual keyboard triggering with a sequencer. The sound-generating
      modules remain the same. Here is the full sequencer definition:
    </td>
  </tr>
</table>

```toml
[[modules]]
name = "Seq"
kind = "sequencer"
bpm = 108.0
steps_per_beat = 2
frequency_targets = ["Osc"]
gate_targets = ["Env"]
steps = [
    { note = "D3", gate = 0.65 },
    { note = "A3", gate = 0.55 },
    { note = "F3", gate = 0.65 },
    { note = "C4", gate = 0.55 },
    { note = "G3", gate = 0.60 },
    { note = "E3", gate = 0.45 },
    { note = "A3", gate = 0.60 },
    { note = "D3", gate = 0.00 },
]
```

The sequencer is itself a module, so it must also appear in the processing
pipeline even though no module consumes its sample output:

```toml
[[connections]]
module = "Seq"
output = 0
inputs = {}
```

In this patch we schedule it first; the other output numbers shift by one.
Its musical events are delivered as messages.

At two steps per beat, each step is an eighth note. The eight steps fill
one bar of 4/4, and at 108 BPM each step lasts approximately 278 ms.

| Beat | First eighth note | Second eighth note |
| --- | --- | --- |
| 1 | D3 | A3 |
| 2 | F3 | C4 |
| 3 | G3 | E3 |
| 4 | A3 | Rest |

This original riff suggests D minor with added ninth and eleventh. 
The `gate` parameter is the fraction of the step for which the gate is open.
Setting `gate = 0` defines a rest, like the eight step in this sequence.
An AD envelope is one-shot, so shortening
a nonzero gate does not necessarily shorten the audible note. It is the AD
attack and decay that determine the shape.

A gate of zero creates a rest while preserving its slot in the loop. Setting
`is_enabled = false` instead skips the step, which changes the pattern's
timing.

### 1f. Modulating the filter with the same envelope

Compare [the filter modulation patch](patch_1f.toml) with the previous
riff and listen for the cutoff sweep on each note.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1f.png" title="Open full-size diagram">
        <img src="images/patch_1f.png" width="260" alt="Signal routing for patch 1f. Modulating the filter with the same envelope">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Now connect the envelope to an additional input: the filter's cutoff
      modulation port. Set the filter's <code>depth = 2.0</code> and change just
      its connection:
    </td>
  </tr>
</table>

```toml
[[connections]]
module = "Filter"
output = 3
inputs = { audio_in = 1, frequency = 2 }
```

The same envelope buffer (2) also continues to feed the VCA's `gain` port.
No duplicate envelope is necessary.

For this filter, with modulation sample `m`, the effective cutoff is
approximately:

```text
cutoff_effective = cutoff * 2^(depth * m)
```

With a base cutoff of 650 Hz and a depth of two octaves, the cutoff rises
towards 2600 Hz while the envelope attacks, then falls back to 650 Hz as
the envelope decays. The note becomes brighter at its onset, then darkens
as it fades. This is a characteristic subtractive synthesis technique.


### 1g. Adding space with Freeverb

Listen for the reverb tail between notes in [the Freeverb patch](patch_1g.toml).

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_1g.png" title="Open full-size diagram">
        <img src="images/patch_1g.png" width="260" alt="Signal routing for patch 1g. Adding space with Freeverb">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Keep the sequencer and the dual envelope modulation from 1f. Add a reverb
      module after the VCA.
    </td>
  </tr>
</table>

```toml
[[modules]]
name = "Reverb"
kind = "reverb"
room_size = 0.82
damping = 0.52
mix = 0.25

[[connections]]
module = "Reverb"
output = 5
inputs = { audio_in = 4 }
```

The Freeverb-style effect creates a sense of acoustic space. `room_size`
controls the persistence of the reverberation, `damping` changes the decay
of high frequencies, and `mix` controls the balance between dry and wet
sound (0 is dry, 1 is wet).

Notice the placement: the VCA shapes the dry note **before** it enters the
reverb. Reflections can continue after the envelope has reached zero.
Putting an amplitude envelope after the reverb would also attenuate those
tails.

## 2. Polyphonic Patches

Here, polyphony means several independently pitched and articulated voices
playing simultaneously. Each has its own oscillator, envelope and VCA, and
its own sequencer. A mixer combines their audio outputs. This is independent
voice routing rather than dynamic keyboard voice allocation.

### 2a. A duet: two voices and a mixer

Play [the duet patch](patch_2a.toml) to hear the bass and arpeggio together.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_2a.png" title="Open full-size diagram">
        <img src="images/patch_2a.png" width="260" alt="Signal routing for patch 2a. A duet: two voices and a mixer">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Start again with simple triangle oscillators and AD envelopes, instead of
      duplicating the more complex unison/filter/reverb chain. The first voice
      plays a low bass line, and the second plays a higher arpeggio adapted from
      1e. Each sequencer controls only its own voice.
    </td>
  </tr>
</table>

| Voice | Pitch sequence | Steps per beat | Steps per loop |
| --- | --- | ---: | ---: |
| Bass | D2 A2 D3 C3 | 1 | 4 |
| Arpeggio | D4 A4 F4 C5 G4 E4 A4 rest | 2 | 8 |

Both sequencers use 108 BPM, so their loops last four beats. The different
pitch registers and rhythms keep the two voices distinct.

The connection that brings the voices together is:

```toml
[[modules]]
name = "Mixer"
kind = "mixer"
gains = { audio_in_1 = 0.40, audio_in_2 = 0.32 }

[[connections]]
module = "Mixer"
output = 8
inputs = { audio_in_1 = 3, audio_in_2 = 7 }
```

Buffers 3 and 7 carry the outputs of the two VCAs. The mixer scales and sums
the voices. Leave room in the gain budget for peaks that coincide.

To try how it works you may set one mixer gain to zero to hear either voice in isolation.
Then restore both.

### 2b. Three voices: a 3:2 polyrhythm

Listen for the glint voice's triplet accents against the arpeggio in
[the polyrhythm patch](patch_2b.toml).

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_2b.png" title="Open full-size diagram">
        <img src="images/patch_2b.png" width="260" alt="Signal routing for patch 2b. Three voices: a 3:2 polyrhythm">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Keep the duet and add a third, high-register sine voice with a short AD
      envelope. Its sequencer runs at the same BPM, but it contains 12 steps with
      three steps per beat. Sparse, bell-like notes leave room for the first two
      voices.
    </td>
  </tr>
</table>

| Part | Steps per beat | Number of steps | Loop length |
| --- | ---: | ---: | ---: |
| Bass | 1 | 4 | 4 beats |
| Arpeggio | 2 | 8 | 4 beats |
| Glint | 3 | 12 | 4 beats |

The eighth-note grid and the triplet grid fit independently into the same
beat. On a common grid of six equal subdivisions, their possible note
onsets are:

| Voice | Subdivisions with possible onsets |
| --- | --- |
| Bass | 1 |
| Arpeggio | 1, 4 |
| Glint | 1, 3, 5 |

This is a 3:2 polyrhythm, not a change of meter. Rests in the glint sequence
make it less mechanical. Three complete independently scheduled voices
now feed the mixer.  This creates polymeter, with nominal phase realignment every 12 beats.

### 2c. Four voices: Lanterns

Hear the full four-voice arrangement in [the Lanterns patch](patch_2c.toml).

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_2c.png" title="Open full-size diagram">
        <img src="images/patch_2c.png" width="260" alt="Signal routing for patch 2c. Four voices: Lanterns">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Each voice has its own sequencer and amplitude envelope. The arpeggio
      envelope also modulates its filter as in 1f. A shared reverb adds cohesion;
      a master VCA leaves additional headroom.
    </td>
  </tr>
</table>

Lanterns is a four-bar original miniature in D minor. The four-bar harmonic
outline is Dm9 – Bbmaj9 – Gm9 – A7sus4 resolving to A7. The
arpeggiated notes imply harmony rather than forming continuous block chords.
The final C-sharp gives the loop a dominant-to-tonic pull back to D minor.

| Voice | Sound design | Musical role | Sequencer |
| --- | --- | --- | --- |
| Bass | Triangle + AD | Low rhythmic foundation | 108 BPM, 1 step/beat, 16 steps |
| Arpeggio | Three detuned sawtooths + modulated filter + AD | Evolving harmonic figure | 108 BPM, 2 steps/beat, 32 steps |
| Glint | Sine + short AD | Sparse, high triplet-grid accents | 108 BPM, 3 steps/beat, 48 steps |
| Pad | Three detuned triangle waves + ADSR | Slow, sustained harmony tones | 27 BPM, 1 step/beat, 4 steps |

The pad introduces a conventional ADSR envelope:

```toml
[[modules]]
name = "PadEnv"
kind = "envelope"
mode = "adsr"
attack_time = 0.30
decay_time = 0.36
sustain_level = 0.58
release_time = 0.42
```

Unlike AD, ADSR holds its sustain level while the gate is open and begins
release when the gate closes. The pad sequencer runs at 27 BPM, one fourth
of the other sequencers' tempo, so each pad step lasts one four-beat bar
at 108 BPM. With gate = 0.72, its gate remains open for about 1.6 seconds,
leaving roughly 0.62 seconds before the next pitch change. Its 0.42-second
release fits inside this gap.

All four sequencers have the same nominal loop duration, approximately
8.89 seconds. No chord sequencer or extra clock module is required; the
independent sequencers are set to related rates and pattern lengths.

The shared mixer uses four inputs:

```toml
[[modules]]
name = "Mixer"
kind = "mixer"
gains = { audio_in_1 = 0.29, audio_in_2 = 0.24, audio_in_3 = 0.15, audio_in_4 = 0.22 }
```

## 3. Advanced topics

The [module reference](../modules.md) lists more sources and effects to
explore. These examples use noise for percussion and an oscillator bank
for layered tones.

### 3.1. Working with noise

Play [the pink noise patch](patch_3_1a.toml) before shaping the noise
into percussion.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_3_1a.png" title="Open full-size diagram">
        <img src="images/patch_3_1a.png" width="260" alt="Signal routing for patch 3.1a Working with noise">
      </a>
    </td>
    <td valign="top" style="border: 0">
      A noise module generates random samples. This patch uses pink noise and
      sends it through a VCA to keep the listening level low. Change
      <code>color</code> to <code>"white"</code> for a brighter sound or
      <code>"brown"</code> for a darker one.
    </td>
  </tr>
</table>

At `rate = 48000.0`, the module updates every sample. Lower the rate to
hear it hold each value longer. Lower `density` to make some updates
silent.

**Example: Shaping noise into percussion**

Run [the noise percussion patch](patch_3_1b.toml) to hear how changes in
cutoff give the hits different tones.

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/patch_3_1b.png" title="Open full-size diagram">
        <img src="images/patch_3_1b.png" width="260" alt="Signal routing for patch 3.1b Shaping noise into percussion">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Add a sequencer, an AD envelope and a resonant low-pass filter to turn the
      continuous noise into a percussion pattern. On each step with a nonzero
      gate, the sequencer sets the filter's base cutoff and triggers the envelope.
    </td>
  </tr>
</table>

As in patch 1f, the envelope shapes both the filter cutoff and the volume.
Its output feeds the filter's `frequency` input, so the cutoff rises on
the attack and falls during decay. The same envelope feeds the VCA's
`gain` input to shape each hit. Lower the filter's `depth` to hear a
smaller cutoff sweep with the same amplitude envelope.

### 3.2. Layering oscillators in a bank

<table width="100%" border="0" style="border: 0">
  <tr style="border: 0">
    <td width="38%" align="center" valign="middle" bgcolor="#f1f5f9"
        style="background-color: #f1f5f9; border: 0; text-align: center; vertical-align: middle">
      <a href="images/oscillator_bank.png" title="Open full-size diagram">
        <img src="images/oscillator_bank.png" width="260" alt="OscillatorBank with a built-in mixer feeding the audio output">
      </a>
    </td>
    <td valign="top" style="border: 0">
      Layering oscillators at different pitches can make a chord or a richer
      tone. An <code>OscillatorBank</code> puts those oscillators and their mixer
      into one module. The oscillators share a waveform, and each has its own
      pitch and gain.
    </td>
  </tr>
</table>

Set the root in hertz or by note name and give the intervals in semitones.
You can also list the notes directly. These three settings all play C major.

| Pitch format | Settings |
| --- | --- |
| Root frequency and intervals | `frequency = 261.63` and `intervals = [0, 4, 7]` |
| Root note and intervals | `note = "C4"` and `intervals = [0, 4, 7]` |
| Notes | `notes = ["C4", "E4", "G4"]` |

Use the built-in mixer's `gains` table to balance the oscillators. Each
oscillator defaults to unity gain. If you include the table, give every
oscillator a gain, starting with `gain_1`. For example, set
`gains = { gain_1 = 1.0, gain_2 = 0.8, gain_3 = 0.5 }` for the three-note
bank above. The bank divides the weighted sum by the number of oscillators.

The [Metallic Bank patch](patch_3_2.toml) layers five square waves
at wider intervals. Its output goes straight to the audio device.

```toml
# Five square oscillators spaced in semitones.
[[modules]]
kind = "oscillator_bank"
name = "Metallic"
note = "G3"
intervals = [0.0, 6.0, 13.0, 19.0, 25.0]
waveform = "square"
gate = true

[[connections]]
module = "Metallic"
output = 0
```

## Where to go next

- **LFO modulation:** connect a slow sine LFO to an oscillator's frequency
  input for vibrato, or to a filter's frequency input for evolving timbre.
  Start with small modulation depths.
- **Independent envelopes:** add a second envelope dedicated to the filter
  if the filter sweep should have a different shape from the volume.
- **Polymeter:** vary sequencer lengths while keeping a common basic beat.
- **Chorus and distortion:** add chorus for motion and saturation for extra
  harmonics. Try them before and after the filter; compare at similar levels.
- **Your own instrument:** replace individual voices while retaining the
  four-input mixer and the shared output effects.

## Troubleshooting
 - If a patch is silent, check oscillator gates, envelope triggers, the VCA
gain connection, sequencer targets and the final output buffer.
 - If notes click, check whether pitch or gate changes happen while audio is nonzero.
Keep the oscillator running and allow enough time for its amplitude
envelope to reach zero before the next pitch change. Hardware performance,
level and synchronization should also be checked by listening on the
target device.
