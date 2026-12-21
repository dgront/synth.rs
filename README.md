# synth.rs

A modular software synthesizer written in Rust. Audio is generated in real time at 48 kHz in mono.

## Get started

You need Rust with Cargo and a working audio output. The project uses PortAudio on macOS and ALSA on Linux, including Raspberry Pi.

| Platform | Audio setup |
| --- | --- |
| macOS | Uses the default output device through PortAudio. If you use Homebrew, you can install the native build dependencies with `brew install portaudio pkg-config`. |
| Debian, Ubuntu, or Raspberry Pi OS | Install the ALSA build dependencies with `sudo apt install libasound2-dev pkg-config`. If playback cannot open the device, set `ALSA_DEVICE` in [`src/settings.rs`](src/settings.rs) to match your setup. The default is `plughw:1,0`. |

Run the built-in patch from the repository root.

```sh
cargo run --release --bin synth
```

To play a custom patch, pass the path to its `.toml` file after `--`. Example patches are in [docs/](docs/).

```sh
cargo run --release --bin synth -- docs/polyrythm.toml
```

Press **Ctrl+C** to stop playback.

See the [sound module reference](docs/modules.md) for all implemented modules, their inputs, and their controls.

## QUAD web interface

```sh
cargo run --features web --bin synth_web -- --instrument quad --port 8080
```

On an iPad on the same network, open the host's LAN IP and port in Safari, for example `http://192.168.1.20:8080/`. The server listens on all IPv4 interfaces by default. To listen on a specific interface, pass its address with `--bind`, for example `--bind 192.168.1.20`.

The instrument and port default to `quad` and `8080`.

Starting `synth_web` plays Glass Geometry through the host's audio output. Stop the server and playback with Ctrl+C.

Drag knobs and faders vertically. Master Volume updates during the drag and commits its final value on release. The master VCA applies each gain on the next audio block. Other knobs and faders send on release, and switches and selectors send immediately. Other playback controls and presets are pending.

You can also play Glass Geometry from the command-line synth.

```sh
cargo run --release --bin synth -- instruments/quad/glass_geometry.toml
```

The first two voices play and the other two have empty sequencers. The filter ENV control maps to `depth`. A depth of zero holds the cutoff at its base value while keeping the envelope connection and its control of the VCA.
