"""Render the tutorial's TOML graphs as SVGs using Python 3.11 or later."""

from dataclasses import dataclass
from html import escape
from pathlib import Path
import tomllib

DIRECTORY = Path(__file__).resolve().parent
WIDTH = 176
HEIGHT = 84
COLUMNS = 246
AUDIO_OUT = "Audio out"
TITLES = {
    "1a": "A single sine wave",
    "1b": "Unison and detuning",
    "1c": "A low-pass filter",
    "1d": "Keyboard and AD envelope",
    "1e": "A sequenced riff",
    "1f": "Envelope modulation",
    "1g": "Adding reverb",
    "2a": "Two voices and a mixer",
    "2b": "Three voices in polyrhythm",
    "2c": "Lanterns",
    "3.1": "Working with noise",
    "3.2": "Shaping noise into percussion",
}

SIGNALS = {"audio": "Audio samples", "modulation": "Modulation samples", "message": "Messages"}


@dataclass
class Node:
    x: int
    y: int
    height: int = HEIGHT

    def left(self, offset=None):
        return self.x, self.y + (self.height // 2 if offset is None else offset)

    def right(self, offset=None):
        return self.x + WIDTH, self.left(offset)[1]

    def top(self, offset=WIDTH // 2):
        return self.x + offset, self.y

    def bottom(self, offset=WIDTH // 2):
        return self.x + offset, self.y + self.height


def details(module):
    name, kind = module["name"], module["kind"]
    if kind == "sequencer":
        return "Sequencer", "controller", [f'{name} · {module["bpm"]:g} BPM',
            f'{len(module["steps"])} steps · {module["steps_per_beat"]} per beat']
    if kind in {"oscillator", "unison_oscillator"}:
        pitch = module.get("note") or f'{module.get("frequency", 440):g} Hz'
        wave = module.get("waveform", "sine")
        if kind == "unison_oscillator":
            return "Unison oscillator", "", [f'{name} · {module["n_voices"]} × {wave}',
                f'Detune {module.get("detune_fraction", 0):g} st']
        return "Oscillator", "", [f"{name} · {wave}", pitch]
    if kind == "envelope":
        mode = module["mode"]
        attack = module["attack_time"] * 1000
        parts = []
        if "decay_time" in module:
            parts.append(f'D {module["decay_time"] * 1000:g} ms')
        if "release_time" in module:
            parts.append(f'R {module["release_time"] * 1000:g} ms')
        return f"{mode.upper()} envelope", "envelope", [f"{name} · A {attack:g} ms", " · ".join(parts)]
    if kind == "biquad_filter":
        cutoff = module.get("cutoff_note") or f'{module.get("cutoff", 440):g} Hz'
        return "Biquad filter", "", [f'{name} · {cutoff} · Q {module["resonance"]:g}',
            f'Depth {module["depth"]:g} octaves']
    if kind == "keyboard":
        return "Keyboard", "controller", ["Terminal input"]
    if kind == "noise":
        return "Noise", "", [f'{name} · {module.get("color", "white")}',
            f'{module.get("rate", 48000):g} Hz · density {module.get("density", 1):g}']
    if kind == "vca":
        return "VCA", "", [name, f'Gain {module["gain"]:g}']
    if kind == "mixer":
        gains = module.get("gains", {})
        return "Mixer", "", [name, f'{len(gains)} inputs' if gains else ""]
    if kind == "freeverb":
        return "Freeverb", "", [name, f'Room {module["room_size"]:g} · mix {module["mix"]:g}']
    if kind == "audio_out":
        return AUDIO_OUT, "output", ["Playback device"]
    raise ValueError(f"Unknown module kind {kind!r}")


def label(x, y, value, css, anchor="start"):
    return f'<text class="{css}" x="{x}" y="{y}" text-anchor="{anchor}">{escape(value)}</text>'


def rounded_path(points):
    path = [f"M{points[0][0]} {points[0][1]}"]
    for previous, corner, following in zip(points, points[1:], points[2:]):
        x, y = corner
        before_x, before_y = previous
        after_x, after_y = following
        incoming = abs(x - before_x) + abs(y - before_y)
        outgoing = abs(x - after_x) + abs(y - after_y)
        if not incoming or not outgoing:
            continue
        radius = min(7, incoming / 2, outgoing / 2)
        begin = x + (before_x - x) * radius / incoming, y + (before_y - y) * radius / incoming
        end = x + (after_x - x) * radius / outgoing, y + (after_y - y) * radius / outgoing
        path.append(f"L{begin[0]:g} {begin[1]:g} Q{x} {y} {end[0]:g} {end[1]:g}")
    path.append(f"L{points[-1][0]} {points[-1][1]}")
    return " ".join(path)


class Diagram:
    def __init__(self, patch):
        self.patch = patch
        self.modules = {m["name"]: m for m in patch["modules"]}
        self.modules[AUDIO_OUT] = {"name": AUDIO_OUT, "kind": "audio_out"}
        if "keyboard" in patch:
            self.modules["Keyboard"] = {"name": "Keyboard", "kind": "keyboard", **patch["keyboard"]}
        self.buffers = {wire["output"]: wire["module"] for wire in patch["connections"]}
        self.positions = {}
        self.paths = []
        self.sockets = {}
        self.annotations = []
        self.edges = set()
        self.signals = set()

    def node(self, name, x, y, height=HEIGHT):
        self.positions[name] = Node(x, y, height)
        return self.positions[name]

    def wire(self, source, target, port, signal, points, caption=None, text=None):
        self.edges.add((source, target, port, signal))
        self.signals.add(signal)
        for x, y in (points[0], points[-1]):
            self.sockets[x, y] = signal
        end = list(points[-1])
        for axis in (0, 1):
            delta = points[-2][axis] - end[axis]
            if delta:
                end[axis] += 5 if delta > 0 else -5
        path = rounded_path([*points[:-1], tuple(end)])
        self.paths.append(f'<path class="wire {signal}" d="{path}" marker-end="url(#arrow-{signal})"/>')
        if caption:
            x, y, anchor = text or ((points[0][0] + points[-1][0]) / 2, points[0][1] - 8, "middle")
            self.annotations.append(label(x, y, caption, f"port-label {signal}", anchor))

    def verify(self):
        actual = set()
        for wire in self.patch["connections"]:
            for port, output in wire.get("inputs", {}).items():
                signal = "audio" if port.startswith("audio_in") else "modulation"
                actual.add((self.buffers[output], wire["module"], port, signal))
        actual.add((self.patch["connections"][-1]["module"], AUDIO_OUT, "output", "audio"))
        for name, module in self.modules.items():
            for kind in ("frequency", "gate"):
                for target in module.get(f"{kind}_targets", []):
                    actual.add((name, target, kind, "message"))
        assert self.edges == actual, (actual - self.edges, self.edges - actual)
        assert self.positions.keys() == self.modules.keys()

    def svg(self, title, stylesheet):
        self.verify()
        width = max(node.x for node in self.positions.values()) + WIDTH + 24
        legend_y = max(node.y + node.height for node in self.positions.values()) + 31
        if len(self.signals) > 1:
            width = max(width, 516)
        height = legend_y + 24
        modules = []
        numbers = {name: index for index, name in self.buffers.items()}
        for name, p in self.positions.items():
            heading, css, lines = details(self.modules[name])
            classes = f"module {css}" if css else "module"
            modules.extend([
                f'<g class="{classes}" data-module="{escape(name, quote=True)}">',
                f'  <rect x="{p.x}" y="{p.y}" width="{WIDTH}" height="{p.height}" rx="7"/>',
                "  " + label(p.x + 12, p.y + 23, heading, "module-title"),
            ])
            if name in numbers:
                modules.append("  " + label(p.x + WIDTH - 10, p.y + 22, f"#{numbers[name]}", "buffer", "end"))
            modules.extend("  " + label(p.x + 12, p.y + 46 + i * 16, line, "module-detail")
                for i, line in enumerate(lines) if line)
            modules.append("</g>")

        markers, legend = [], []
        for i, (signal, description) in enumerate(
            (item for item in SIGNALS.items() if item[0] in self.signals)
        ):
            markers.extend([
                f'<marker id="arrow-{signal}" markerWidth="7" markerHeight="7" refX="6" refY="3" orient="auto" markerUnits="userSpaceOnUse">',
                f'  <path class="arrow {signal}" d="M0 0 L6 3 L0 6 Z"/>',
                "</marker>",
            ])
            x = 25 + i * 160
            legend.extend([
                f'<path class="wire {signal}" d="M{x} {legend_y} h25"/>',
                label(x + 33, legend_y + 4, description, f"legend-label {signal}"),
            ])
        sockets = [f'<circle class="socket {signal}" cx="{x}" cy="{y}" r="4"/>'
            for (x, y), signal in self.sockets.items()]
        return "\n".join([
            '<?xml version="1.0" encoding="UTF-8"?>',
            '<!-- Generated by ../generate_diagrams.py. Style source is ../patch-diagrams.css. -->',
            f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="img" aria-labelledby="title description">',
            f'<title id="title">{escape(title)}</title>',
            '<desc id="description">Signal and control routing for the tutorial patch. Numbered badges show output buffer indices.</desc>',
            f'<style><![CDATA[\n{stylesheet.rstrip()}\n]]></style>',
            '<style>@import url("../patch-diagrams.css");</style>',
            '<defs>',
            '<pattern id="grid" width="18" height="18" patternUnits="userSpaceOnUse"><circle class="grid-dot" cx="4" cy="4" r="0.7"/></pattern>',
            *markers,
            '</defs>',
            '<rect class="canvas" width="100%" height="100%"/>',
            '<rect width="100%" height="100%" fill="url(#grid)"/>',
            label(24, 35, title, "heading"),
            *self.paths, *modules, *sockets, *self.annotations, *legend,
            '</svg>', '',
        ])


def horizontal(diagram):
    names = [wire["module"] for wire in diagram.patch["connections"]] + [AUDIO_OUT]
    for index, name in enumerate(names):
        height = 65 if name == AUDIO_OUT else HEIGHT
        diagram.node(name, 24 + index * COLUMNS, 67 + HEIGHT // 2 - height // 2, height)
    for source, target in zip(names, names[1:]):
        start = diagram.positions[source].right()
        end = diagram.positions[target].left()
        port = "output" if target == AUDIO_OUT else "audio_in"
        diagram.wire(source, target, port, "audio", [start, end], "audio_in" if target != AUDIO_OUT else None)


def single_voice(diagram, key):
    noise = key == "3.2"
    source, envelope, filter_name = ("Noise1", "Env1", "Filter1") if noise else ("Osc", "Env", "Filter")
    controller = "Keyboard" if key == "1d" else "Seq"
    seq = diagram.node(controller, 24, 68)
    env = diagram.node(envelope, 24 + COLUMNS, 68)
    osc = diagram.node(source, 24, 252)
    filt = diagram.node(filter_name, 24 + COLUMNS, 252)
    amp = diagram.node("VCA", 24 + 2 * COLUMNS, 252)
    diagram.wire(controller, envelope, "gate", "message", [seq.right(), env.left()], "Gate")
    if noise:
        start, end = seq.bottom(), filt.top(48)
        diagram.wire(controller, filter_name, "frequency", "message",
            [start, (start[0], 208), (end[0], 208), end], "Frequency (Hz)", (206, 200, "middle"))
    else:
        start, end = seq.bottom(), osc.top()
        diagram.wire(controller, source, "frequency", "message", [start, end], "Frequency (Hz)", (start[0] + 9, 204, "start"))
    if noise or key in {"1f", "1g"}:
        offset = 116 if noise else WIDTH // 2
        start, end = env.bottom(offset), filt.top(offset)
        diagram.wire(envelope, filter_name, "frequency", "modulation", [start, end], "frequency", (start[0] + 9, 204, "start"))

    start, end = env.right(), amp.top()
    diagram.wire(envelope, "VCA", "gain", "modulation", [start, (end[0], start[1]), end],
        "gain", (start[0] + 62, start[1] - 8, "middle"))
    diagram.wire(source, filter_name, "audio_in", "audio", [osc.right(), filt.left()], "audio_in")
    diagram.wire(filter_name, "VCA", "audio_in", "audio", [filt.right(), amp.left()], "audio_in")

    last = "VCA"
    if key == "1g":
        reverb = diagram.node("Reverb", amp.x, 393)
        start = amp.bottom()
        diagram.wire("VCA", "Reverb", "audio_in", "audio", [start, reverb.top()], "audio_in",
            (start[0] + 9, 366, "start"))
        last = "Reverb"
    output = diagram.node(AUDIO_OUT, amp.x, diagram.positions[last].y + 141, 65)
    diagram.wire(last, AUDIO_OUT, "output", "audio", [diagram.positions[last].bottom(), output.top()])


def parallel_voices(diagram, key):
    names = ["Bass", "Arp", "Glint", "Pad"][:{"2a": 2, "2b": 3, "2c": 4}[key]]
    titles = {"Bass": "Bass", "Arp": "Arpeggio", "Glint": "Glint", "Pad": "Pad"}
    amp_x = 24 + COLUMNS * (3 if key == "2c" else 2)
    for index, voice in enumerate(names):
        top = 82 + 227 * index
        diagram.annotations.append(label(24, top - 12, titles[voice], "lane-title"))
        seq = diagram.node(f"{voice}Seq", 24, top + 108)
        osc = diagram.node(f"{voice}Osc", 24 + COLUMNS, top + 108)
        env = diagram.node(f"{voice}Env", osc.x, top)
        amp = diagram.node(f"{voice}VCA", amp_x, top + 108)

        start, end = seq.top(), env.left()
        diagram.wire(f"{voice}Seq", f"{voice}Env", "gate", "message",
            [start, (start[0], end[1]), end], "Gate", (start[0] + 50, end[1] - 8, "middle"))
        diagram.wire(f"{voice}Seq", f"{voice}Osc", "frequency", "message",
            [seq.right(), osc.left()], "Frequency", (seq.right()[0] + 35, seq.right()[1] - 8, "middle"))

        if f"{voice}Filter" in diagram.modules:
            filt = diagram.node(f"{voice}Filter", 24 + 2 * COLUMNS, osc.y)
            start, end = env.right(61), filt.top()
            diagram.wire(f"{voice}Env", f"{voice}Filter", "frequency", "modulation",
                [start, (end[0], start[1]), end], "frequency", (start[0] + 59, start[1] - 8, "middle"))
            diagram.wire(f"{voice}Osc", f"{voice}Filter", "audio_in", "audio", [osc.right(), filt.left()], "audio_in")
            diagram.wire(f"{voice}Filter", f"{voice}VCA", "audio_in", "audio", [filt.right(), amp.left()], "audio_in")
        else:
            diagram.wire(f"{voice}Osc", f"{voice}VCA", "audio_in", "audio", [osc.right(), amp.left()], "audio_in")

        start, end = env.right(24), amp.top()
        diagram.wire(f"{voice}Env", f"{voice}VCA", "gain", "modulation",
            [start, (end[0], start[1]), end], "gain", (start[0] + 58, start[1] - 8, "middle"))

    first = diagram.positions[f"{names[0]}VCA"].right()[1]
    last = diagram.positions[f"{names[-1]}VCA"].right()[1]
    mixer = diagram.node("Mixer", amp_x + COLUMNS + 16, (first + last) // 2 - 52, 104)
    for index, voice in enumerate(names):
        amp = diagram.positions[f"{voice}VCA"]
        start, end = amp.right(), mixer.left(22 + index * (60 // (len(names) - 1)))
        turn = mixer.x - 16 - 24 * min(index, len(names) - 1 - index)
        caption_y = start[1] - 8 if end[1] >= start[1] else start[1] + 16
        diagram.wire(f"{voice}VCA", "Mixer", f"audio_in_{index + 1}", "audio",
            [start, (turn, start[1]), (turn, end[1]), end],
            f"audio_in_{index + 1}", (start[0] + 6, caption_y, "start"))

    chain = ["Mixer"] + (["Reverb", "Master"] if key == "2c" else []) + [AUDIO_OUT]
    for source, target in zip(chain, chain[1:]):
        node = diagram.positions[source]
        next_node = diagram.node(target, node.x, node.y + node.height + 53, 65 if target == AUDIO_OUT else HEIGHT)
        start = node.bottom()
        is_output = target == AUDIO_OUT
        diagram.wire(source, target, "output" if is_output else "audio_in", "audio", [start, next_node.top()],
            None if is_output else "audio_in", (start[0] + 9, start[1] + 26, "start"))


def main():
    stylesheet = (DIRECTORY / "patch-diagrams.css").read_text()
    images = DIRECTORY / "images"
    images.mkdir(exist_ok=True)
    for path in sorted(DIRECTORY.glob("*.toml")):
        key = path.stem.removeprefix("patch_").replace("_", ".")
        diagram = Diagram(tomllib.loads(path.read_text()))
        if key in {"1a", "1b", "1c", "3.1"}:
            horizontal(diagram)
        elif key.startswith("2"):
            parallel_voices(diagram, key)
        else:
            single_voice(diagram, key)
        title = f"Patch {key} · {TITLES[key]}"
        (images / f"{path.stem}.svg").write_text(diagram.svg(title, stylesheet))


if __name__ == "__main__":
    main()
