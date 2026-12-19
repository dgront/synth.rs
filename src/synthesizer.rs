use std::collections::{BTreeSet, HashMap};
use std::fs::{self, OpenOptions};
use std::io;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};

use toml::{Table, Value};

use crate::devices::{AudioResult, Device};
use crate::keyboard::{Keyboard, KeyboardConfig};
use crate::modules::{modules_from_toml_table, Input, Module, ModuleConfig, Parameter, RtMessage};
use crate::sequencer::{Sequencer, SequencerConfig};
use crate::settings::{BUFFER_FRAMES, CHANNELS};

pub struct PipelineStep {
    pub module_id: String,
    pub inputs: HashMap<Input, usize>,
    pub output: usize,
}

pub(crate) fn read_connections(patch: &Table) -> io::Result<Vec<PipelineStep>> {

    let entries = patch.get("connections").and_then(Value::as_array)
        .ok_or_else(|| invalid_config("expected a connections array"))?;

    entries.iter().enumerate().map(|(index, entry)| {
            let table = entry.as_table().ok_or_else(|| invalid_config(format!("connections[{index}] must be a table")))?;
            read_connection(table).map_err(|error| invalid_config(format!("connections[{index}]: {error}")))
        }).collect()
}

fn read_connection(table: &Table) -> io::Result<PipelineStep> {

    let module_id = table.get("module").and_then(Value::as_str)
        .ok_or_else(|| invalid_config("module must be a string"))?.to_owned();
    let output = table.get("output").and_then(buffer_index)
        .ok_or_else(|| invalid_config("output must be a nonnegative buffer index"))?;
    let mut inputs = HashMap::new();
    if let Some(value) = table.get("inputs") {
        let ports = value.as_table().ok_or_else(|| invalid_config("inputs must be a table"))?;
        for (port, value) in ports {
            let input = port.parse::<Input>().map_err(invalid_config)?;
            let buffer = buffer_index(value).ok_or_else(|| {
                invalid_config(format!("inputs.{port} must be a nonnegative buffer index"))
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
    let table = value.as_table().ok_or_else(|| invalid_config(format!("{name} must be a table")))?;
    decode(table).map(Some).map_err(|error| invalid_config(format!("{name}: {error}")))
}

pub(crate) fn read_sequencers(patch: &Table) -> io::Result<Vec<SequencerConfig>> {
    let Some(value) = patch.get("sequencers") else {
        let single = read_optional_section(patch, "sequencer", SequencerConfig::from_toml_table)?;
        return Ok(single.into_iter().collect());
    };
    if patch.contains_key("sequencer") {
        return Err(invalid_config("use either [sequencer] or [[sequencers]]"));
    }
    let entries = value.as_array().ok_or_else(|| invalid_config("sequencers must be an array"))?;
    entries.iter().enumerate().map(|(index, entry)| {
        let table = entry.as_table()
            .ok_or_else(|| invalid_config(format!("sequencers[{index}] must be a table")))?;
        SequencerConfig::from_toml_table(table)
            .map_err(|error| invalid_config(format!("sequencers[{index}]: {error}")))
    }).collect()
}

pub(crate) fn validate_patch(module_configs: &[ModuleConfig], pipeline: &[PipelineStep],
        keyboard: Option<&KeyboardConfig>, sequencers: &[SequencerConfig]) -> io::Result<HashMap<usize, usize>> {

    if pipeline.is_empty() {
        return Err(invalid_config("the synth requires at least one pipeline step"));
    }

    let mut modules = HashMap::new();
    for module in module_configs {
        let name = module.name();
        if modules.insert(name, module).is_some() {
            return Err(invalid_config(format!("duplicate module name {name:?}")));
        }
    }

    let mut outputs = BTreeSet::new();
    for step in pipeline {
        let name = step.module_id.as_str();
        let module = modules.get(name).ok_or_else(|| {
            invalid_config(format!("pipeline refers to unknown module {name:?}"))
        })?;
        if matches!(
            module,
            ModuleConfig::Chorus { .. }
                | ModuleConfig::Freeverb { .. }
                | ModuleConfig::LowPassFilter { .. }
                | ModuleConfig::BiquadFilter { .. }
                | ModuleConfig::VCA { .. }
        ) && !step.inputs.contains_key(&Input::AudioIn) {
            return Err(invalid_config(format!("module {name:?} requires AudioIn")));
        }
        for (&port, &buffer) in &step.inputs {
            if matches!(module, ModuleConfig::Mixer { .. }) != matches!(port, Input::MixerChannel(_)) {
                return Err(invalid_config(format!("module {name:?} cannot use input {port:?}")));
            }
            if buffer >= step.output || !outputs.contains(&buffer) {
                return Err(invalid_config(format!(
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
                return Err(invalid_config(format!(
                    "{controller} refers to unknown module {target:?}"
                )));
            }
        }
        Ok(())
    };
    if let Some(keyboard) = keyboard {
        validate_targets("keyboard", &keyboard.frequency_targets, &keyboard.gate_targets)?;
    }
    for (index, sequencer) in sequencers.iter().enumerate() {
        let label = format!("sequencers[{index}]");
        validate_targets(label.as_str(), &sequencer.frequency_targets, &sequencer.gate_targets)?;
    }
    // Keep the relative order of buffer IDs and allocate one buffer for each output ID.
    Ok(outputs.into_iter().enumerate().map(|(index, id)| (id, index)).collect())
}

fn invalid_config(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub(crate) fn advance_sequencers(sequencers: &mut [Sequencer], frame: u64, mut emit: impl FnMut(&str, Parameter)) {
    // Dispatch by frame across tracks. Equal frames follow patch order.
    while let Some((index, next))
        = sequencers.iter().map(Sequencer::next_event_frame)
            .enumerate().min_by_key(|&(_, next)| next) {
                if next > frame || next == u64::MAX { break; }
                sequencers[index].advance_to(next, &mut emit);
            }
}


pub struct Synthesizer {
    tx: SyncSender<RtMessage>,
    rx: Receiver<RtMessage>,
    modules: HashMap<String, Box<dyn Module>>,
    device: Device,
    buffers: Vec<[f32; BUFFER_FRAMES]>,
    pipeline: Vec<PipelineStep>,
    keyboard: Option<Keyboard>,
    sequencers: Vec<Sequencer>,
    frame: u64,
}

impl Synthesizer {
    /// Loads modules, connections, and optional controllers from a TOML file.
    pub fn from_toml(path: &Path) -> AudioResult<Self> {
        Self::from_toml_str(&fs::read_to_string(path)?)
    }

    pub fn from_toml_str(source: &str) -> AudioResult<Self> {
        let patch = source.parse::<Table>()?;
        let configs = modules_from_toml_table(&patch)?;
        let pipeline = read_connections(&patch)?;
        let keyboard = read_optional_section(&patch, "keyboard", KeyboardConfig::from_toml_table)?;
        let sequencers = read_sequencers(&patch)?;
        let buffers = validate_patch(&configs, &pipeline, keyboard.as_ref(), &sequencers)?;
        let modules = configs.into_iter().map(ModuleConfig::build).collect::<io::Result<Vec<_>>>()?;

        let mut synth = Self::new(Device::new()?);
        synth.buffers.try_reserve_exact(buffers.len())?;
        for module in modules {
            synth.add_module(module);
        }
        for mut step in pipeline {
            for input in step.inputs.values_mut() {
                *input = buffers[input];
            }
            synth.add_connection(&step.module_id, step.inputs, buffers[&step.output]);
        }
        synth.keyboard = keyboard.map(|config| config.build(synth.sender()));
        synth.sequencers = sequencers.into_iter().map(|config| config.build(synth.sender()))
            .collect::<io::Result<Vec<_>>>()?;
        Ok(synth)
    }

    pub fn new(device: Device) -> Self {
        let (tx, rx) = sync_channel(1024);
        let modules: HashMap<String, Box<dyn Module>> = HashMap::new();
        Self { tx, rx, modules, device, buffers: Vec::new(), pipeline: Vec::new(),
            keyboard: None, sequencers: Vec::new(), frame: 0 }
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

    /// Send a message to a module in the synthesizer.
    pub fn send_message(&self, message: RtMessage) {
        let _ = self.tx.send(message);
    }

    pub fn run(&mut self) -> AudioResult<()> {

        if let Some(mut keyboard) = self.keyboard.take() {
            std::thread::spawn(move || keyboard.run());
        }
        let mut buffer = [0.0f32; BUFFER_FRAMES * CHANNELS];

        loop {
            while let Ok(message) = self.rx.try_recv() {
                self.handle_message(message);
            }
            let modules = &mut self.modules;
            advance_sequencers(&mut self.sequencers, self.frame, |target, value| {
                if let Some(module) = modules.get_mut(target) {
                    module.set_parameter(value);
                }
            });

            // Execute the synthesis pipeline.
            for step in &self.pipeline {
                let output_idx = step.output;

                // Split buffers to borrow the output mutably and earlier input buffers immutably.
                let (before, output_and_after) =
                    self.buffers.split_at_mut(output_idx);

                let output = &mut output_and_after[0];

                let inputs: HashMap<Input, &[f32]> = step.inputs
                    .iter()
                    .map(|(&input_type, &buffer_idx)| {
                        (
                            input_type,
                            &before[buffer_idx][..],
                        )
                    })
                    .collect();

                let module = self.modules
                    .get_mut(&step.module_id)
                    .expect("Unknown module in pipeline");

                module.sample(&inputs, output);
            }

            // Use the output of the last pipeline step.
            let final_idx = self.pipeline.last().unwrap().output;
            let final_buffer = &self.buffers[final_idx];

            // Convert mono to interleaved audio channels.
            for (frame, &sample) in final_buffer.iter().enumerate() {
                for channel in 0..CHANNELS {
                    buffer[frame * CHANNELS + channel] = sample;
                }
            }

            self.frame += BUFFER_FRAMES as u64;
            self.device.write(&buffer)?;
            // self.debug("debug.tsv").unwrap();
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
