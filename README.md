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
