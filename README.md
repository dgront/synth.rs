# synth.rs

A versatile modular software synthesizer written in Rust with web GUI support. 

It features a variety of modules, including oscillators, filters, envelopes, LFOs, mixers, and effects. The synthesizer can be controlled via a web interface or through command-line patches defined in TOML files. 

**Winter Bells** — Christmas-inspired demo composition in D minor.


https://github.com/user-attachments/assets/b6e754bb-a435-46d3-bc93-75dca2e847a7



## Get started

You need Rust with Cargo and a working audio output. The project uses PortAudio on macOS and ALSA on Linux, including Raspberry Pi.

| Platform | Audio setup |
| --- | --- |
| macOS | Uses the default output device through PortAudio. If you use Homebrew, you can install the native build dependencies with `brew install portaudio pkg-config`. |
| Debian, Ubuntu, or Raspberry Pi OS | Install the ALSA build dependencies with `sudo apt install libasound2-dev pkg-config`. If playback cannot open the device, set `ALSA_DEVICE` in [`src/settings.rs`](src/settings.rs) to match your setup. The default is `plughw:1,0`. |

## Command line interface
Compile and run the command line client; by default it plays a built-in patch from the repository root.

```sh
cargo run --release --bin synth
```

### Playing a custom patch
To play a custom patch, pass the path to its `.toml` file after `--` or just execute the command line app with a parameter:

```sh
cargo run --release --bin synth -- docs/polyrythm.toml
./targets/release/synth ./docs/winter_bells.toml
```

Example patches are in [docs/](docs/).

Press **Ctrl+C** to stop playback.

### Creating your own patch 
[The tutorial](docs/patching-tutorial/patching-tutorial.md) shows how to progress from a simple sine wave to a patch with four voices

See the [sound module reference](docs/modules.md) for all implemented modules, their inputs, and their controls.

### Record a patch offline

With FFmpeg on your `PATH`, pass `--record` and a positive `--duration` in seconds.

```sh
cargo run --release --bin synth -- docs/winter_bells.toml --record winter-bells.mp4 --duration 30
```

Recording uses the patch's sequencers and DSP without opening an audio device or reading the keyboard. Duration is rounded to the nearest sample. Use `.wav` for uncompressed float PCM, `.flac` for lossless FLAC, `.mp3` for MP3, or `.mp4` for 192 kbps AAC audio. Choose a new filename for each recording.

## QUAD web interface

```sh
cargo run --features web --bin synth_web -- --instrument quad --port 8080
```
or just:
```sh
./target/release/synth_web
```

<a href="docs/images/quad.png">
  <img align="right"
       width="45%"
       src="docs/images/Quad_screen.png"
       alt="Quad synthesizer web interface"
       title="Click to enlarge">
</a>

On a device on the same network, open the host's LAN IP and port in Safari, for example `http://192.168.1.20:8080/`. The server listens on all IPv4 interfaces by default. To listen on a specific interface, pass its address with `--bind`, for example `--bind 192.168.1.20`.

The instrument and port default to `quad` and `8080`.

The server lists TOML presets from `instruments/quad/`. Use `--patch-dir` to choose another folder.

```sh
cargo run --features web --bin synth_web -- --patch-dir instruments/quad
```

The server plays Glass Geometry at startup when available, or the first preset by filename. Select a preset and press **LOAD** to start a fresh synthesizer and reload the panel. QUAD controls target the module names in the bundled patches, such as `voice-1-osc` and `seq-1`. Stop the server and playback with Ctrl+C.

Use **PAUSE** to hold playback at its current position and **PLAY** to resume. Knob edits still apply while playback is paused.

Drag knobs and faders vertically to hear changes during the drag. The page sends changed values about every 30 ms and sends the final value on release. Sequencer gate transitions to and from OFF enter the queue immediately.

Each sequencer pitch knob moves up to twelve semitones in either direction from A in the selected octave. Changing the octave transposes all eight slots. A gate of `0%` plays a rest. Turn one detent lower to `OFF` to skip the slot, then turn right to add it back as a rest. STEPS shows the number of enabled slots.

Select **AR** to sustain a note across a 100% gate. **AD** plays one attack and decay per gate opening, so a held gate lets the note decay to silence.

