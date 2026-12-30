(function () {
    "use strict";

    var panel = document.getElementById("quad");
    var drag = null;
    var pending = [];
    var loadingPreset = false;
    var dragInterval = 30;
    var notes = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    var gateOff = -0.05;
    var highestPitch = 8 * 12 + 11;
    // Minimum, maximum, increment, and optional display unit.
    var percent = [0, 1, 0.01, "%"];
    var rate = [0.01, 5, 0.01, "Hz"];
    var ranges = {
        "osc-tune": [-24, 24, 1],
        "osc-voices": [1, 8, 1],
        "osc-detune": [0, 2, 0.01],
        "lfo-rate": rate,
        "lfo-depth": [0, 0.1, 0.01],
        "filter-cutoff": [20, 8000, 10],
        "filter-resonance": [0.1, 10, 0.1],
        "filter-env": [0, 4, 0.1],
        "envelope-attack": [0, 1, 0.005, "s"],
        "envelope-decay-release": [0, 2, 0.005, "s"],
        "bpm": [10, 300, 1],
        "beats": [1, 32, 1],
        "octave": [0, 8, 1],
        "pitch": [-12, 12, 1],
        "gate": [gateOff, 1, 0.05, "%"],
        "fader": percent,
        "chorus-rate": rate,
        "chorus-depth": percent,
        "chorus-mix": percent,
        "reverb-room": percent,
        "reverb-damping": percent,
        "reverb-mix": percent,
        "master-volume": percent
    };
    var controls = {};
    var initialValues = {};
    var currentSteps = [];
    var meters = [];
    // LED thresholds from bottom to top, in dB relative to full scale.
    var meterThresholds = [-54, -48, -42, -36, -30, -24, -20, -16, -12, -9, -6, -3, 0];

    function byId(id) {
        return document.getElementById(id);
    }

    function setClass(element, name, on) {
        var classes = " " + element.className + " ";
        var token = " " + name + " ";
        if ((classes.indexOf(token) !== -1) === on) { return; }
        element.className = (on ? classes + name : classes.replace(token, " ")).trim();
    }

    function paintActivity(activity) {
        var sequencers = activity.sequencers || {};
        var levels = (activity.mixers || {}).mixer || {};
        for (var channel = 1; channel <= 4; channel += 1) {
            var seq = "seq-" + channel;
            var state = sequencers[seq];
            var step = state && state.step !== null ? byId(seq + "-step-" + (state.step + 1)) : null;
            var previous = currentSteps[channel];
            if (previous && previous !== step) {
                setClass(previous, "is-current", false);
                setClass(previous, "is-triggered", false);
            }
            if (step) {
                setClass(step, "is-current", true);
                setClass(step, "is-triggered", state.gate === true);
            }
            currentSteps[channel] = step;

            var level = levels[channel] || 0;
            var db = 20 * Math.log(level) / Math.LN10;
            var segments = meters[channel];
            for (var index = 0; index < segments.length; index += 1) {
                setClass(segments[index], "is-active", db >= meterThresholds[segments.length - 1 - index]);
            }
        }
    }

    function pollActivity() {
        if (loadingPreset) { return; }
        var request = new XMLHttpRequest();
        request.open("GET", "/api/activity", true);
        request.onreadystatechange = function () {
            if (request.readyState !== 4) { return; }
            request.onreadystatechange = null;
            if (loadingPreset) { return; }
            var activity;
            if (request.status === 200) {
                try { activity = JSON.parse(request.responseText); }
                catch (error) { activity = null; }
            }
            paintActivity(activity || {});
            setTimeout(pollActivity, 50);
        };
        request.send(null);
    }

    function send(id, value, replace) {
        if (loadingPreset || window.location.protocol === "file:") { return; }
        // Only replace the last unsent value so other messages keep their order.
        var last = pending.length - 1;
        if (replace && last > 0 && pending[last].id === id) {
            pending[last].value = value;
            return;
        }
        pending.push({ id: id, value: value });
        if (pending.length === 1) { sendNext(); }
    }

    function sendNext() {
        var request = new XMLHttpRequest();
        request.open("POST", "/control", true);
        request.setRequestHeader("Content-Type", "application/json");
        request.onreadystatechange = function () {
            if (request.readyState !== 4) { return; }
            request.onreadystatechange = null;
            pending.shift();
            if (pending.length) { sendNext(); }
        };
        request.send(JSON.stringify(pending[0]));
    }

    function sequenceId(control) {
        return control.element.id.split("-").slice(0, 2).join("-");
    }

    function pitchIndex(control, octave) {
        return octave * 12 + 9 + control.value;
    }

    function selectedOctave(control) {
        return controls[sequenceId(control) + "-octave"].value;
    }

    function sendPitch(control) {
        var pitch = pitchIndex(control, selectedOctave(control));
        send(control.element.id, 440 * Math.pow(2, (pitch - 57) / 12), true);
    }

    function commitControl(control, previous) {
        var id = control.element.id;
        if (control.kind === "pitch") {
            sendPitch(control);
        } else if (control.kind === "gate") {
            var enable = id.slice(0, -4) + "enable";
            if (control.value === gateOff) {
                send(enable, false);
            } else {
                send(id, control.value, true);
                if (previous === gateOff) { send(enable, true); }
            }
            paintStepCount(sequenceId(control));
        } else {
            send(id, control.value, true);
        }
    }

    function paintStepCount(seq) {
        var count = 0;
        for (var index = 1; index <= 8; index += 1) {
            if (controls[seq + "-step-" + index + "-gate"].value !== gateOff) { count += 1; }
        }
        byId(seq + "-steps-value").textContent = count;
    }

    function displayValue(control) {
        var value = control.value;
        var unit = control.range[3];
        if (control.kind === "pitch") {
            var pitch = pitchIndex(control, selectedOctave(control));
            return notes[pitch % 12] + Math.floor(pitch / 12);
        }
        if (control.kind === "gate" && value === gateOff) { return "OFF"; }
        if (unit === "%") { return Math.round(value * 100) + "%"; }
        return value + (unit || "");
    }

    function paint(control) {
        var element = control.element;
        var value = control.value;
        var position = (value - control.range[0]) / (control.range[1] - control.range[0]);
        position = Math.max(0, Math.min(1, position));
        var text = displayValue(control);
        if (control.label) { control.label.textContent = text; }
        if (control.pointer) {
            control.pointer.setAttribute("transform", "rotate(" + (270 * position - 135) + " 32 32)");
        }
        if (control.thumb) {
            control.thumb.style.top = Math.round(62 * (1 - position)) + "px";
        }
        if (element.tagName !== "SELECT") {
            element.setAttribute("aria-valuenow", value);
            element.setAttribute("aria-valuetext", text);
        }
        if (control.kind === "gate") {
            var step = element.id.slice(0, -5);
            var stepElement = byId(step);
            setClass(stepElement, "is-disabled", value === gateOff);
            setClass(stepElement, "is-rest", value === 0);
            setClass(byId(step + "-pitch"), "is-disabled", value === gateOff);
            setClass(element, "is-disabled", value === gateOff);
        }
    }

    function update(control, value) {
        var range = control.range;
        var clamped = Math.max(range[0], Math.min(range[1], value));
        if (control.kind === "pitch") {
            var center = selectedOctave(control) * 12 + 9;
            clamped = Math.max(-center, Math.min(highestPitch - center, clamped));
        }
        control.value = Number((range[0] + Math.round((clamped - range[0]) / range[2]) * range[2]).toFixed(3));
        paint(control);
    }

    function selectNumber(event) {
        var element = event.currentTarget;
        var control = controls[element.id];
        var seq = sequenceId(control);
        var value = Number(element.value);
        if (control.kind === "octave") {
            var pitches = [];
            for (var index = 1; index <= 8; index += 1) {
                var step = controls[seq + "-step-" + index + "-pitch"];
                var pitch = pitchIndex(step, value);
                if (pitch < 0 || pitch > highestPitch) {
                    element.value = control.value;
                    return;
                }
                pitches.push(step);
            }
            update(control, value);
            for (index = 0; index < pitches.length; index += 1) {
                paint(pitches[index]);
                sendPitch(pitches[index]);
            }
            return;
        }
        update(control, value);
        send(element.id, control.value);
    }

    function touchWithId(list, id) {
        for (var index = 0; index < list.length; index += 1) {
            if (list[index].identifier === id) { return list[index]; }
        }
        return null;
    }

    function startDrag(event) {
        var touch = event.changedTouches && event.changedTouches[0];
        if (drag || (!touch && event.button !== 0)) { return; }
        event.preventDefault();
        var control = controls[event.currentTarget.id];
        drag = {
            control: control,
            value: control.value,
            y: touch ? touch.clientY : event.clientY,
            touchId: touch ? touch.identifier : null,
            lastValue: control.value,
            lastSendTime: -Infinity,
            sendTimer: null
        };
    }

    function dragPoint(event) {
        if (!drag) { return null; }
        if (drag.touchId === null) { return event.changedTouches ? null : event; }
        return event.changedTouches ? touchWithId(event.changedTouches, drag.touchId) : null;
    }

    function moveDrag(event) {
        var point = dragPoint(event);
        if (!point) { return; }
        event.preventDefault();
        var control = drag.control;
        var span = control.range[1] - control.range[0];
        var travel = control.kind === "fader" ? 62 : 140;
        update(control, drag.value + (drag.y - point.clientY) * span / travel);
        if (control.value === drag.lastValue) { return; }
        if (control.kind === "gate" && (control.value === gateOff || drag.lastValue === gateOff)) {
            sendDragControl();
        } else if (drag.sendTimer === null) {
            var delay = dragInterval - (Date.now() - drag.lastSendTime);
            if (delay <= 0) { sendDragControl(); }
            else { drag.sendTimer = setTimeout(sendDragControl, delay); }
        }
    }

    function sendDragControl() {
        if (drag.sendTimer !== null) {
            clearTimeout(drag.sendTimer);
            drag.sendTimer = null;
        }
        var control = drag.control;
        if (control.value === drag.lastValue) { return; }
        commitControl(control, drag.lastValue);
        drag.lastValue = control.value;
        drag.lastSendTime = Date.now();
    }

    function endDrag(cancelled) {
        var control = drag.control;
        if (cancelled) { update(control, drag.value); }
        sendDragControl();
        drag = null;
    }

    function finishDrag(event) {
        if (!dragPoint(event)) { return; }
        event.preventDefault();
        endDrag(event.type === "touchcancel");
    }

    function stepWithKey(event) {
        var control = controls[event.currentTarget.id];
        var key = event.keyCode;
        var amount = key === 38 || key === 39 ? 1 : key === 37 || key === 40 ? -1 : 0;
        if (!amount) { return; }
        event.preventDefault();
        var previous = control.value;
        update(control, previous + amount * control.range[2]);
        if (control.value !== previous) { commitControl(control, previous); }
    }

    function initControl(element) {
        var kind = element.getAttribute("data-control");
        var range = ranges[kind];
        var control = {
            element: element,
            kind: kind,
            range: range,
            value: Number(initialValues[element.id] === undefined ? element.getAttribute("data-value") : initialValues[element.id]),
            label: byId(element.id + "-value"),
            pointer: element.querySelector(".knob-indicator"),
            thumb: element.querySelector(".fader-thumb")
        };
        controls[element.id] = control;
        if (element.tagName === "SELECT") {
            element.options.length = 0;
            for (var value = range[0]; value <= range[1]; value += range[2]) {
                element.options.add(new Option(value, value));
            }
            element.value = control.value;
            element.addEventListener("change", selectNumber, false);
            return;
        }
        if (control.pointer) {
            control.pointer.setAttribute("x1", "32");
            control.pointer.setAttribute("y1", "19");
            control.pointer.setAttribute("x2", "32");
            control.pointer.setAttribute("y2", "9");
        }
        var label = element.getAttribute("aria-label") || "BPM";
        element.setAttribute("aria-label", label.split(":")[0]);
        element.setAttribute("role", "slider");
        element.setAttribute("aria-valuemin", range[0]);
        element.setAttribute("aria-valuemax", range[1]);
        if (control.thumb) { element.setAttribute("aria-orientation", "vertical"); }
        element.addEventListener("touchstart", startDrag, false);
        element.addEventListener("mousedown", startDrag, false);
        element.addEventListener("keydown", stepWithKey, false);
    }

    function setPressed(button, on) {
        button.setAttribute("aria-pressed", on ? "true" : "false");
        setClass(button, "is-on", on);
    }

    function paintOscillatorGate(gate, on) {
        var channel = gate.id.split("-")[1];
        setPressed(gate, on);
        gate.textContent = on ? "ON" : "OFF";
        setClass(byId("voice-" + channel), "is-inactive", !on);
        setClass(byId("mixer-channel-" + channel).parentNode, "is-inactive", !on);
    }

    var presetSettings = panel.querySelectorAll("[data-preset-id]");
    var index;
    for (index = 0; index < presetSettings.length; index += 1) {
        var setting = presetSettings[index];
        initialValues[setting.getAttribute("data-preset-id")] = setting.getAttribute("data-value");
    }
    var elements = panel.querySelectorAll("[data-control]");
    for (index = 0; index < elements.length; index += 1) { initControl(elements[index]); }
    for (index = 0; index < elements.length; index += 1) { paint(controls[elements[index].id]); }
    for (index = 1; index <= 4; index += 1) {
        paintStepCount("seq-" + index);
        meters[index] = byId("mixer-channel-" + index + "-meter").querySelectorAll(".meter-segment");
    }

    byId("preset-form").addEventListener("submit", function () {
        loadingPreset = true;
        pending.splice(1);
    }, false);

    panel.addEventListener("touchmove", moveDrag, false);
    panel.addEventListener("touchend", finishDrag, false);
    panel.addEventListener("touchcancel", finishDrag, false);
    document.addEventListener("mousemove", moveDrag, false);
    document.addEventListener("mouseup", finishDrag, false);
    window.addEventListener("blur", function () {
        if (drag) { endDrag(true); }
    }, false);

    var gates = panel.querySelectorAll(".osc-gate button");
    for (index = 0; index < gates.length; index += 1) {
        var initialGate = initialValues[gates[index].id];
        if (initialGate !== undefined) { paintOscillatorGate(gates[index], initialGate === "true"); }
        gates[index].addEventListener("click", function (event) {
            var gate = event.currentTarget;
            var on = gate.getAttribute("aria-pressed") !== "true";
            paintOscillatorGate(gate, on);
            send(gate.id, on);
        }, false);
    }

    var choices = panel.querySelectorAll(".waveform input[type=radio], .envelope-mode input[type=radio]");
    for (index = 0; index < choices.length; index += 1) {
        var initialChoice = initialValues[choices[index].parentNode.id];
        if (initialChoice !== undefined) { choices[index].checked = choices[index].value === initialChoice; }
        choices[index].addEventListener("change", function (event) {
            var option = event.currentTarget;
            if (!option.checked) { return; }
            var group = option.parentNode;
            var open = group.querySelector(".waveform-open");
            if (open) { open.checked = false; }
            send(group.id, option.value);
        }, false);
    }

    var selects = panel.querySelectorAll(".filter-type select");
    for (index = 0; index < selects.length; index += 1) {
        var initialType = initialValues[selects[index].id];
        if (initialType !== undefined) { selects[index].value = initialType; }
        selects[index].addEventListener("change", function (event) {
            var select = event.currentTarget;
            send(select.id, select.value);
        }, false);
    }

    var play = byId("transport-play");
    var pause = byId("transport-pause");
    var transport = panel.querySelectorAll(".transport button[type=button]");
    for (index = 0; index < transport.length; index += 1) {
        transport[index].addEventListener("click", function (event) {
            var button = event.currentTarget;
            play.setAttribute("aria-pressed", button === play ? "true" : "false");
            pause.setAttribute("aria-pressed", button === pause ? "true" : "false");
            send(button.id, true);
        }, false);
    }

    if (window.location.protocol !== "file:") { pollActivity(); }
}());
