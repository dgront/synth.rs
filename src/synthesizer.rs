use std::collections::{BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;

use toml::{Table, Value};

use crate::devices::{AudioResult, Device};
use crate::io_utils::invalid_data;
use crate::keyboard::{Keyboard, KeyboardConfig};
use crate::modules::{modules_from_toml_table, Input, Module, ModuleConfig, RtMessage};
use crate::playback_state::PlaybackState;
use crate::settings::{BUFFER_FRAMES, CHANNELS};

pub struct PipelineStep {
    pub module_id: String,
    pub inputs: HashMap<Input, usize>,
    pub output: usize,
}

pub(crate) fn read_connections(patch: &Table) -> io::Result<Vec<PipelineStep>> {

    let entries = patch.get("connections").and_then(Value::as_array)
        .ok_or_else(|| invalid_data("expected a connections array"))?;

    entries.iter().enumerate().map(|(index, entry)| {
            let table = entry.as_table().ok_or_else(|| invalid_data(format!("connections[{index}] must be a table")))?;
            read_connection(table).map_err(|error| invalid_data(format!("connections[{index}]: {error}")))
        }).collect()
}

fn read_connection(table: &Table) -> io::Result<PipelineStep> {

    let module_id = table.get("module").and_then(Value::as_str)
        .ok_or_else(|| invalid_data("module must be a string"))?.to_owned();
    let output = table.get("output").and_then(buffer_index)
        .ok_or_else(|| invalid_data("output must be a nonnegative buffer index"))?;
    let mut inputs = HashMap::new();
    if let Some(value) = table.get("inputs") {
        let ports = value.as_table().ok_or_else(|| invalid_data("inputs must be a table"))?;
        for (port, value) in ports {
            let input = port.parse::<Input>().map_err(invalid_data)?;
            let buffer = buffer_index(value).ok_or_else(|| {
                invalid_data(format!("inputs.{port} must be a nonnegative buffer index"))
            })?;
            inputs.insert(input, buffer);
        }
    }
    Ok(PipelineStep { module_id, inputs, output })
}

fn buffer_index(value: &Value) -> Option<usize> {
    usize::try_from(value.as_integer()?).ok()
}

fn read_optional_section<T>(patch: &Table, name: &str, decode: impl FnOnce(&Table) -> io::Result<T>) -> io::Result<Option<T>> {

    let Some(value) = patch.get(name) else {
        return Ok(None);
    };
    let table = value.as_table().ok_or_else(|| invalid_data(format!("{name} must be a table")))?;
    decode(table).map(Some).map_err(|error| invalid_data(format!("{name}: {error}")))
}


pub(crate) fn validate_patch(module_configs: &[ModuleConfig], pipeline: &[PipelineStep],
        keyboard: Option<&KeyboardConfig>) -> io::Result<HashMap<usize, usize>> {

    if pipeline.is_empty() {
        return Err(invalid_data("the synth requires at least one pipeline step"));
    }

    let mut modules = HashMap::new();
    for module in module_configs {
        let name = module.name();
        if modules.insert(name, module).is_some() {
            return Err(invalid_data(format!("duplicate module name {name:?}")));
        }
    }

    let mut outputs = BTreeSet::new();
    for step in pipeline {
        let name = step.module_id.as_str();
        let module = modules.get(name).ok_or_else(|| {
            invalid_data(format!("pipeline refers to unknown module {name:?}"))
        })?;
        if matches!(module, ModuleConfig::Noise { .. }) && !step.inputs.is_empty() {
            return Err(invalid_data(format!("module {name:?} does not accept sample inputs")));
        }
        if matches!(
            module,
            ModuleConfig::Chorus { .. }
                | ModuleConfig::Distortion { .. }
                | ModuleConfig::Freeverb { .. }
                | ModuleConfig::LowPassFilter { .. }
                | ModuleConfig::BiquadFilter { .. }
                | ModuleConfig::VCA { .. }
        ) && !step.inputs.contains_key(&Input::AudioIn) {
            return Err(invalid_data(format!("module {name:?} requires AudioIn")));
        }
        for (&port, &buffer) in &step.inputs {
            if matches!(module, ModuleConfig::Mixer { .. }) != matches!(port, Input::MixerChannel(_)) {
                return Err(invalid_data(format!("module {name:?} cannot use input {port:?}")));
            }
            match (module, port) {
                (ModuleConfig::OscillatorBank { .. }, Input::Frequency) => {}
                (ModuleConfig::OscillatorBank { intervals, .. }, Input::ChannelGain(channel))
                    if (1..=intervals.len()).contains(&channel) => {}
                (ModuleConfig::OscillatorBank { .. }, _) | (_, Input::ChannelGain(_)) => {
                    return Err(invalid_data(format!("module {name:?} cannot use input {port:?}")));
                }
                _ => {}
            }
            if buffer >= step.output || !outputs.contains(&buffer) {
                return Err(invalid_data(format!(
                    "module {name:?} input {port:?} requires an earlier producer of buffer {buffer} below output {}",
                    step.output
                )));
            }
        }
        outputs.insert(step.output);
    }

    let validate_targets = |controller: &str, frequency_targets: &[String], gate_targets: &[String]| {
        for target in frequency_targets.iter().chain(gate_targets) {
            if !modules.contains_key(target.as_str()) {
                return Err(invalid_data(format!(
                    "{controller} refers to unknown module {target:?}"
                )));
            }
        }
        Ok(())
    };
    if let Some(keyboard) = keyboard {
        validate_targets("keyboard", &keyboard.frequency_targets, &keyboard.gate_targets)?;
    }

    // Keep the relative order of buffer IDs and allocate one buffer for each output ID.
    Ok(outputs.into_iter().enumerate().map(|(index, id)| (id, index)).collect())
}


pub struct Synthesizer {
    tx: SyncSender<RtMessage>,
    rx: Receiver<RtMessage>,
    modules: HashMap<String, Box<dyn Module>>,
    device: Option<Device>,
    buffers: Vec<[f32; BUFFER_FRAMES]>,
    pipeline: Vec<PipelineStep>,
    keyboard: Option<Keyboard>,
    frame: u64,
    activity: Arc<PlaybackState>,
}

impl Synthesizer {
    /// Loads modules, connections, and optional controllers from a TOML file.
    pub fn from_toml(path: &Path) -> AudioResult<Self> {
        Self::from_toml_str(&fs::read_to_string(path)?)
    }

    pub fn from_toml_str(source: &str) -> AudioResult<Self> {
        Self::load_patch(source, Some(Device::new()?))
    }

    /// Loads a patch for offline rendering without opening a playback device.
    pub fn from_toml_str_offline(source: &str) -> AudioResult<Self> {
        Self::load_patch(source, None)
    }

    fn load_patch(source: &str, device: Option<Device>) -> AudioResult<Self> {
        let mut synth = Self::with_device(device);
        let patch = source.parse::<Table>()?;
        let configs = modules_from_toml_table(&patch)?;
        let pipeline = read_connections(&patch)?;
        let keyboard = read_optional_section(&patch, "keyboard", KeyboardConfig::from_toml_table)?;
        let buffers = validate_patch(&configs, &pipeline, keyboard.as_ref())?;
        let mut activity = PlaybackState::default();
        synth.buffers.try_reserve_exact(buffers.len())?;
        for config in configs {
            let name = config.name().to_owned();
            let channels = pipeline.iter().filter(|step| step.module_id == name).flat_map(|step| step.inputs.keys())
                .filter_map(|input| match input {
                    Input::MixerChannel(channel) => Some(*channel),
                    _ => None,
                });
            synth.add_module(config.build_with_activity(synth.tx.clone(), &mut activity, channels)?);
        }
        synth.activity = Arc::new(activity);
        for mut step in pipeline {
            for input in step.inputs.values_mut() {
                *input = buffers[input];
            }
            synth.add_connection(&step.module_id, step.inputs, buffers[&step.output]);
        }
        synth.keyboard = keyboard.map(|config| config.build(synth.sender()));
        Ok(synth)
    }

    pub fn new(device: Device) -> Self {
        Self::with_device(Some(device))
    }

    fn with_device(device: Option<Device>) -> Self {
        let (tx, rx) = sync_channel(1024);
        let modules: HashMap<String, Box<dyn Module>> = HashMap::new();
        Self { tx, rx, modules, device, buffers: Vec::new(), pipeline: Vec::new(), keyboard: None, frame: 0,
            activity: Arc::default() }
    }

    pub fn add_module(&mut self, module: Box<dyn Module>) {
        let name = module.name().to_string();
        self.modules.insert(name, module);
    }

    pub fn add_connection(&mut self, module_name: &str, inputs: HashMap<Input, usize>, output: usize) {

        if !self.modules.contains_key(module_name) {
            eprintln!("Module {} not found", module_name);
            return;
        }

        // ---------- Ensure all referenced buffers exist.
        let max_index = inputs.values().copied().chain(std::iter::once(output)).max().unwrap();
        // ---------- Create a new buffer if necessary. Initialize with zeros.
        if max_index >= self.buffers.len() {
            self.buffers.resize(max_index + 1, [0.0; BUFFER_FRAMES]);
        }
        // ---------- Add the module to the processing pipeline.
        self.pipeline.push(PipelineStep { module_id: module_name.to_string(), inputs, output});
    }

    pub fn sender(&self) -> SyncSender<RtMessage> {
        self.tx.clone()
    }

    /// Returns the shared activity for sequencers and mixers loaded from the patch.
    pub fn activity(&self) -> Arc<PlaybackState> {
        Arc::clone(&self.activity)
    }

    /// Send a message to a module in the synthesizer.
    pub fn send_message(&self, message: RtMessage) {
        let _ = self.tx.send(message);
    }

    pub fn run(&mut self) -> AudioResult<()> {
        if self.device.is_none() {
            return Err("Offline synthesizer has no playback device".into());
        }
        if let Some(mut keyboard) = self.keyboard.take() {
            std::thread::spawn(move || keyboard.run());
        }
        self.run_while(|| true)
    }

    /// Plays audio blocks while the caller's predicate is true.
    pub fn run_while(&mut self, keep_running: impl Fn() -> bool) -> AudioResult<()> {
        self.run_with_pause(keep_running, || false)
    }

    /// Writes silence while paused without advancing the synthesis pipeline.
    pub fn run_with_pause(&mut self, keep_running: impl Fn() -> bool, paused: impl Fn() -> bool) -> AudioResult<()> {
        if self.device.is_none() { return Err("Offline synthesizer has no playback device".into()); }
        let mut buffer = [0.0f32; BUFFER_FRAMES * CHANNELS];

        while keep_running() {
            self.fill_playback_block(&mut buffer, paused());
            self.device.as_mut().unwrap().write(&buffer)?;
        }
        Ok(())
    }

    fn fill_playback_block(&mut self, buffer: &mut [f32; BUFFER_FRAMES * CHANNELS], paused: bool) {
        if paused {
            self.handle_pending_messages();
            buffer.fill(0.0);
            return;
        }
        for (frame, &sample) in buffer.chunks_exact_mut(CHANNELS).zip(self.render_block(BUFFER_FRAMES)) {
            frame.fill(sample);
        }
    }

    /// Processes queued messages and renders up to `BUFFER_FRAMES` mono samples.
    ///
    /// Returns the audio buffer of the highest index, which by convention is the final audio line.
    pub fn render_block(&mut self, frames: usize) -> &[f32] {
        assert!((1..=BUFFER_FRAMES).contains(&frames));
        self.handle_pending_messages();

        for step in &self.pipeline {
            // Borrow this output mutably and its earlier input buffers immutably.
            let (before, output_and_after) = self.buffers.split_at_mut(step.output);
            let output = &mut output_and_after[0][..frames];
            let inputs = step.inputs.iter().map(|(&input, &index)| (input, &before[index][..frames])).collect();
            let module = self.modules.get_mut(&step.module_id).expect("Unknown module in pipeline");
            module.sample(&inputs, output);
        }

        self.frame += frames as u64;
        let final_idx = self.pipeline.last().unwrap().output;
        &self.buffers[final_idx][..frames]
    }

    fn handle_pending_messages(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.handle_message(message);
        }
    }

    fn handle_message(&mut self, message: RtMessage) {
        if let Some(module) = self.modules.get_mut(&message.receiver_module) {
            module.set_parameter(message.value);
        }
    }

    fn debug(&self, fname: &str) -> io::Result<()> {

        let file = OpenOptions::new().create(true).append(true).open(fname)?;
        let mut writer = BufWriter::new(file);
        for i in 0..BUFFER_FRAMES {
            for (j, buffer) in self.buffers.iter().enumerate() {
                if j > 0 { write!(writer, "\t")?; }
                write!(writer, "{}", buffer[i])?;
            }
            writeln!(writer)?;
        }
        writer.flush()
    }
}

#[cfg(test)]
#[path = "../tests/synthesizer/playback.rs"]
mod playback_tests;
