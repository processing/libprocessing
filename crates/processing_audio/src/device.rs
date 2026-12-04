//! Device selection and stream lifecycle; replaces seedling's `CpalPlatformPlugin`.
//!
//! A lost output is never replaced by another device (unsafe with DC-coupled CV).

use std::cell::RefCell;
use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy_seedling::context::{
    AudioContext, PreStreamRestartEvent, SampleRate, StreamRestartEvent, StreamStartEvent,
};
use bevy_seedling::firewheel::FirewheelContext;
use bevy_seedling::firewheel::cpal::cpal::ErrorKind;
use bevy_seedling::firewheel::cpal::cpal::traits::DeviceTrait;
use bevy_seedling::firewheel::cpal::{
    CpalConfig, CpalInputConfig, CpalOutputConfig, CpalStream, DeviceId, DeviceInfo,
    HostEnumerator, IoStreamError, default_host_enumerator,
};

use processing_core::config::{Config, ConfigKey};
use processing_core::error::{ProcessingError, Result};

/// ~5 ms at 48 kHz.
pub const DEFAULT_BLOCK_FRAMES: u32 = 256;
/// Minimum graph ports, so patches survive narrower devices.
pub const DEFAULT_GRAPH_CHANNELS: u32 = 8;
pub const MAX_GRAPH_CHANNELS: u32 = 64;
const PROBE_INTERVAL: Duration = Duration::from_secs(1);
const STREAM_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_QUEUED_EVENTS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioDevice {
    Default,
    /// Exact (case-insensitive) or substring match.
    Named(String),
}

impl AudioDevice {
    fn label(&self) -> String {
        match self {
            AudioDevice::Default => "default".to_string(),
            AudioDevice::Named(name) => name.clone(),
        }
    }
}

/// `"default"`, `"none"`, or part of a device name.
pub fn parse_device(value: &str) -> Option<AudioDevice> {
    match value.trim().to_lowercase().as_str() {
        "none" | "" => None,
        "default" => Some(AudioDevice::Default),
        _ => Some(AudioDevice::Named(value.trim().to_string())),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioStatus {
    Running,
    OutputLost,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AudioEvent {
    OutputLost {
        device: String,
    },
    OutputRestored {
        device: String,
    },
    InputLost {
        device: String,
    },
    InputRestored {
        device: String,
    },
    /// Graph is kept.
    StreamRestarted {
        sample_rate: u32,
        block_frames: u32,
    },
    /// Retried.
    StreamFailed {
        message: String,
    },
    /// Raise `ConfigKey::AudioGraphChannels` to reach the extra channels.
    DeviceWiderThanGraph {
        device_channels: u32,
        graph_channels: u32,
    },
    Xrun {
        input: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioInfo {
    pub status: AudioStatus,
    pub sample_rate: u32,
    pub block_frames: u32,
    pub device_inputs: u32,
    pub device_outputs: u32,
    /// Fixed at init.
    pub graph_inputs: u32,
    /// Fixed at init.
    pub graph_outputs: u32,
    /// Seconds.
    pub input_to_output_latency: f64,
    pub output_device: Option<String>,
    pub input_device: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct StreamReport {
    sample_rate: u32,
    block_frames: u32,
    device_inputs: u32,
    device_outputs: u32,
    input_to_output_latency: f64,
    out_device_id: Option<DeviceId>,
    in_device_id: Option<DeviceId>,
}

#[derive(Resource)]
pub(crate) struct AudioDeviceState {
    pub want_output: AudioDevice,
    pub want_input: Option<AudioDevice>,
    pub sample_rate: Option<u32>,
    pub block_frames: u32,
    pub graph_inputs: u32,
    pub graph_outputs: u32,
    status: AudioStatus,
    input_lost: bool,
    output_name: Option<String>,
    input_name: Option<String>,
    stream: Option<StreamReport>,
    events: VecDeque<AudioEvent>,
    last_probe: Option<Instant>,
}

impl AudioDeviceState {
    pub fn from_config(config: Option<&Config>) -> Self {
        let get = |key| config.and_then(|c| c.get(key)).map(|s| s.as_str());
        let want_output = get(ConfigKey::AudioOutputDevice)
            .and_then(parse_device)
            .unwrap_or(AudioDevice::Default);
        let want_input = match get(ConfigKey::AudioInputDevice) {
            Some(value) => parse_device(value),
            // no microphone unless asked for
            None => None,
        };
        let parse_u32 = |key| get(key).and_then(|s| s.trim().parse::<u32>().ok());
        let min_channels = parse_u32(ConfigKey::AudioGraphChannels)
            .unwrap_or(DEFAULT_GRAPH_CHANNELS)
            .clamp(1, MAX_GRAPH_CHANNELS);

        Self {
            want_output,
            want_input,
            sample_rate: parse_u32(ConfigKey::AudioSampleRate),
            block_frames: parse_u32(ConfigKey::AudioBlockFrames).unwrap_or(DEFAULT_BLOCK_FRAMES),
            graph_inputs: min_channels,
            graph_outputs: min_channels,
            status: AudioStatus::Running,
            input_lost: false,
            output_name: None,
            input_name: None,
            stream: None,
            events: VecDeque::new(),
            last_probe: None,
        }
    }

    /// Only before the audio context exists.
    pub fn fit_graph_to_devices(&mut self) {
        let host = default_host_enumerator();
        if let Some(ch) = find_device(&host.output_devices(), &self.want_output)
            .and_then(|d| device_channels(&host, &d.id, false))
        {
            self.graph_outputs = self.graph_outputs.max(ch.min(MAX_GRAPH_CHANNELS));
        }
        if let Some(want) = &self.want_input
            && let Some(ch) = find_device(&host.input_devices(), want)
                .and_then(|d| device_channels(&host, &d.id, true))
        {
            self.graph_inputs = self.graph_inputs.max(ch.min(MAX_GRAPH_CHANNELS));
        }
    }

    fn push(&mut self, event: AudioEvent) {
        if self.events.len() >= MAX_QUEUED_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    pub fn drain_events(&mut self) -> Vec<AudioEvent> {
        self.events.drain(..).collect()
    }

    pub fn status(&self) -> AudioStatus {
        self.status
    }

    pub fn info(&self, fallback_rate: Option<u32>) -> AudioInfo {
        let s = self.stream.clone().unwrap_or_default();
        AudioInfo {
            status: self.status,
            sample_rate: if self.stream.is_some() {
                s.sample_rate
            } else {
                fallback_rate.unwrap_or(0)
            },
            block_frames: if self.stream.is_some() {
                s.block_frames
            } else {
                self.block_frames
            },
            device_inputs: s.device_inputs,
            device_outputs: s.device_outputs,
            graph_inputs: self.graph_inputs,
            graph_outputs: self.graph_outputs,
            input_to_output_latency: s.input_to_output_latency,
            output_device: self.output_name.clone(),
            input_device: self.input_name.clone(),
        }
    }
}

pub(crate) fn find_device<'a>(
    devices: &'a [DeviceInfo],
    want: &AudioDevice,
) -> Option<&'a DeviceInfo> {
    match want {
        AudioDevice::Default => devices.iter().find(|d| d.is_default),
        AudioDevice::Named(name) => {
            let names: Vec<&str> = devices
                .iter()
                .map(|d| d.name.as_deref().unwrap_or(""))
                .collect();
            match_name(&names, name).map(|i| &devices[i])
        }
    }
}

/// Exact (case-insensitive) match, else first substring match.
pub(crate) fn match_name(names: &[&str], needle: &str) -> Option<usize> {
    let needle = needle.to_lowercase();
    names
        .iter()
        .position(|n| n.to_lowercase() == needle)
        .or_else(|| {
            names
                .iter()
                .position(|n| n.to_lowercase().contains(&needle))
        })
}

fn device_name(info: &DeviceInfo) -> String {
    info.name
        .clone()
        .unwrap_or_else(|| "<unnamed device>".into())
}

fn device_channels(host: &HostEnumerator, id: &DeviceId, input: bool) -> Option<u32> {
    let device = host.get_device(id)?;
    let config = if input {
        device.default_input_config().ok()?
    } else {
        device.default_output_config().ok()?
    };
    Some(config.channels() as u32)
}

pub(crate) fn list_devices(input: bool) -> Vec<String> {
    let host = default_host_enumerator();
    let devices = if input {
        host.input_devices()
    } else {
        host.output_devices()
    };
    sorted_names(&devices)
        .into_iter()
        .enumerate()
        .map(|(i, name)| format!("{i}: {name}"))
        .collect()
}

fn sorted_names(devices: &[DeviceInfo]) -> Vec<String> {
    let mut names: Vec<String> = devices.iter().map(device_name).collect();
    names.sort();
    names
}

pub(crate) fn device_by_index(index: usize, input: bool) -> Result<AudioDevice> {
    let host = default_host_enumerator();
    let devices = if input {
        host.input_devices()
    } else {
        host.output_devices()
    };
    sorted_names(&devices)
        .into_iter()
        .nth(index)
        .map(AudioDevice::Named)
        .ok_or(ProcessingError::AudioDeviceIndexNotFound(index))
}

/// So typos fail instead of looking like a lost device.
pub(crate) fn check_device_exists(want: &AudioDevice, input: bool) -> Result<()> {
    let AudioDevice::Named(name) = want else {
        return Ok(());
    };
    let host = default_host_enumerator();
    let devices = if input {
        host.input_devices()
    } else {
        host.output_devices()
    };
    if find_device(&devices, want).is_some() {
        return Ok(());
    }
    let available = sorted_names(&devices);
    let available = if available.is_empty() {
        "none".to_string()
    } else {
        available.join(", ")
    };
    Err(ProcessingError::AudioDeviceNotFound(
        name.clone(),
        available,
    ))
}

// cpal streams aren't always `Send`, so the stream lives on seedling's audio thread.
thread_local! {
    static STREAM: RefCell<Option<CpalStream>> = const { RefCell::new(None) };
}

struct Health {
    output_ok: bool,
    input_ok: bool,
    xruns: Vec<bool>,
}

fn poll_health(context: &mut AudioContext) -> Option<Health> {
    context.with(|_| {
        STREAM.with_borrow_mut(|stream| {
            let stream = stream.as_mut()?;
            let mut xruns = Vec::new();
            for error in stream.poll_status() {
                let (input, err) = match &error {
                    IoStreamError::Input(e) => (true, e),
                    IoStreamError::Output(e) => (false, e),
                };
                match err.kind() {
                    ErrorKind::Xrun => xruns.push(input),
                    ErrorKind::DeviceChanged => {}
                    _ => warn!("audio stream: {error}"),
                }
            }
            Some(Health {
                output_ok: stream.output_stream_ok(),
                input_ok: stream.input_stream_ok(),
                xruns,
            })
        })
    })
}

fn drop_stream(context: &mut AudioContext) {
    context.with(|cx| STREAM.with_borrow_mut(|stream| release_stream(cx, stream)));
}

fn release_stream(cx: &mut FirewheelContext, slot: &mut Option<CpalStream>) {
    if slot.take().is_some() {
        wait_until_inactive(cx);
    }
}

/// Firewheel won't reactivate until the processor is handed back.
pub(crate) fn wait_until_inactive(cx: &mut FirewheelContext) {
    let began = Instant::now();
    while cx.is_active() {
        if began.elapsed() > STREAM_TIMEOUT {
            warn!("audio processor still active {STREAM_TIMEOUT:?} after its stream stopped");
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn open_stream(
    context: &mut AudioContext,
    config: CpalConfig,
) -> std::result::Result<StreamReport, String> {
    context.with(move |cx| {
        STREAM.with_borrow_mut(|slot| {
            release_stream(cx, slot);
            let stream = CpalStream::new(cx, config).map_err(|e| e.to_string())?;
            let info = stream.info();
            let report = StreamReport {
                sample_rate: info.sample_rate.get(),
                block_frames: info.max_block_frames.get(),
                device_inputs: info.num_stream_in_channels,
                device_outputs: info.num_stream_out_channels,
                input_to_output_latency: info.input_to_output_latency_seconds,
                out_device_id: info.out_device_id.clone(),
                in_device_id: info.in_device_id.clone(),
            };
            *slot = Some(stream);
            Ok(report)
        })
    })
}

/// Publishes `SampleRate`/`StreamStartEvent` even with no device, so seedling finishes setup.
pub(crate) fn start_stream(world: &mut World) {
    start_or_restart(world);
    let state = world.resource::<AudioDeviceState>();
    if state.status == AudioStatus::OutputLost {
        let device = state.want_output.label();
        warn!("audio output {device:?} not found; waiting for it to appear");
    }
    if !world.contains_resource::<SampleRate>() {
        let rate = world
            .resource::<AudioDeviceState>()
            .sample_rate
            .and_then(NonZeroU32::new)
            .unwrap_or(NonZeroU32::new(48_000).unwrap());
        world.insert_resource(SampleRate::new(rate));
        world.trigger(StreamStartEvent { sample_rate: rate });
    }
}

pub(crate) fn manage_stream(world: &mut World) {
    let health = poll_health(&mut world.resource_mut::<AudioContext>());

    if let Some(health) = health {
        let mut state = world.resource_mut::<AudioDeviceState>();
        for input in health.xruns {
            state.push(AudioEvent::Xrun { input });
        }
        if !health.input_ok && !state.input_lost {
            state.input_lost = true;
            let device = state.input_name.take().unwrap_or_default();
            state.push(AudioEvent::InputLost { device });
        }
        if !health.output_ok {
            mark_output_lost(&mut state);
            drop_stream(&mut world.resource_mut::<AudioContext>());
        }
    }

    let state = world.resource::<AudioDeviceState>();
    let waiting =
        state.status == AudioStatus::OutputLost || (state.input_lost && state.want_input.is_some());
    if waiting
        && state
            .last_probe
            .is_none_or(|t| t.elapsed() >= PROBE_INTERVAL)
    {
        let back = wanted_devices_present(state);
        world.resource_mut::<AudioDeviceState>().last_probe = Some(Instant::now());
        if back {
            start_or_restart(world);
        }
    }
}

pub(crate) fn manage_restart_now(world: &mut World) {
    start_or_restart(world);
    world.flush();
}

fn mark_output_lost(state: &mut AudioDeviceState) {
    if state.status != AudioStatus::OutputLost {
        state.status = AudioStatus::OutputLost;
        let device = state
            .output_name
            .take()
            .unwrap_or_else(|| state.want_output.label());
        state.push(AudioEvent::OutputLost { device });
    }
    state.stream = None;
}

fn wanted_devices_present(state: &AudioDeviceState) -> bool {
    let host = default_host_enumerator();
    let output_present = find_device(&host.output_devices(), &state.want_output).is_some();
    if state.status == AudioStatus::OutputLost {
        return output_present;
    }
    match &state.want_input {
        Some(want) if state.input_lost => {
            output_present && find_device(&host.input_devices(), want).is_some()
        }
        _ => false,
    }
}

fn start_or_restart(world: &mut World) {
    let host = default_host_enumerator();
    let outputs = host.output_devices();
    let inputs = host.input_devices();

    let (want_output, want_input, sample_rate, block_frames, graph_inputs, graph_outputs) = {
        let s = world.resource::<AudioDeviceState>();
        (
            s.want_output.clone(),
            s.want_input.clone(),
            s.sample_rate,
            s.block_frames,
            s.graph_inputs,
            s.graph_outputs,
        )
    };

    let Some(output) = find_device(&outputs, &want_output).cloned() else {
        mark_output_lost(&mut world.resource_mut::<AudioDeviceState>());
        drop_stream(&mut world.resource_mut::<AudioContext>());
        return;
    };
    let input = want_input
        .as_ref()
        .and_then(|want| find_device(&inputs, want))
        .cloned();

    let config = CpalConfig {
        output: CpalOutputConfig {
            device_id: Some(output.id.clone()),
            desired_sample_rate: sample_rate,
            desired_block_frames: Some(block_frames),
            // never fall back to another device
            fallback: false,
            ..default()
        },
        input: input.as_ref().map(|input| CpalInputConfig {
            device_id: Some(input.id.clone()),
            desired_block_frames: Some(block_frames),
            fallback: false,
            fail_on_no_input: false,
            ..default()
        }),
    };

    let was_running = world.contains_resource::<SampleRate>();
    if was_running {
        world.trigger(PreStreamRestartEvent);
    }

    let opened = open_stream(&mut world.resource_mut::<AudioContext>(), config);
    let report = match opened {
        Ok(report) if report.out_device_id.as_ref() == Some(&output.id) => report,
        Ok(_) => {
            // cpal fell back to another device mid-open
            drop_stream(&mut world.resource_mut::<AudioContext>());
            mark_output_lost(&mut world.resource_mut::<AudioDeviceState>());
            return;
        }
        Err(message) => {
            let mut state = world.resource_mut::<AudioDeviceState>();
            mark_output_lost(&mut state);
            state.push(AudioEvent::StreamFailed { message });
            return;
        }
    };

    let rate = NonZeroU32::new(report.sample_rate).unwrap_or(NonZeroU32::MIN);
    match world.get_resource::<SampleRate>() {
        Some(current) => {
            let previous_rate = current.get();
            current.set(rate);
            world.trigger(StreamRestartEvent {
                previous_rate,
                current_rate: rate,
            });
        }
        None => {
            world.insert_resource(SampleRate::new(rate));
            world.trigger(StreamStartEvent { sample_rate: rate });
        }
    }

    let mut state = world.resource_mut::<AudioDeviceState>();
    let output_name = device_name(&output);
    if state.status == AudioStatus::OutputLost && state.stream.is_none() && was_running {
        state.push(AudioEvent::OutputRestored {
            device: output_name.clone(),
        });
    }
    let input_name = input
        .as_ref()
        .filter(|i| report.in_device_id.as_ref() == Some(&i.id))
        .map(device_name);
    match (&input_name, state.input_lost) {
        (Some(name), true) => {
            state.input_lost = false;
            state.push(AudioEvent::InputRestored {
                device: name.clone(),
            });
        }
        (None, false) if want_input.is_some() => {
            state.input_lost = true;
            let device = want_input.as_ref().map(|w| w.label()).unwrap_or_default();
            state.push(AudioEvent::InputLost { device });
        }
        _ => {}
    }
    if was_running {
        state.push(AudioEvent::StreamRestarted {
            sample_rate: report.sample_rate,
            block_frames: report.block_frames,
        });
    }
    for (device_channels, graph_channels) in [
        (report.device_outputs, graph_outputs),
        (report.device_inputs, graph_inputs),
    ] {
        if device_channels > graph_channels {
            state.push(AudioEvent::DeviceWiderThanGraph {
                device_channels,
                graph_channels,
            });
        }
    }
    state.status = AudioStatus::Running;
    state.output_name = Some(output_name);
    state.input_name = input_name;
    state.stream = Some(report);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_names_exact_then_partial() {
        let names = [
            "MacBook Pro Speakers",
            "ES-9",
            "ES-9 Extra",
            "BlackHole 2ch",
        ];
        assert_eq!(match_name(&names, "es-9"), Some(1));
        assert_eq!(match_name(&names, "extra"), Some(2));
        assert_eq!(match_name(&names, "BLACKHOLE"), Some(3));
        assert_eq!(match_name(&names, "missing"), None);
        let names = ["Synth Out", "Synth"];
        assert_eq!(match_name(&names, "synth"), Some(1));
    }

    #[test]
    fn parses_device_settings() {
        assert_eq!(parse_device("default"), Some(AudioDevice::Default));
        assert_eq!(parse_device(" Default "), Some(AudioDevice::Default));
        assert_eq!(parse_device("none"), None);
        assert_eq!(
            parse_device("ES-9"),
            Some(AudioDevice::Named("ES-9".to_string()))
        );
    }

    #[test]
    fn config_sets_initial_state() {
        let mut config = Config::new();
        config.set(ConfigKey::AudioOutputDevice, "ES-9".into());
        config.set(ConfigKey::AudioInputDevice, "none".into());
        config.set(ConfigKey::AudioBlockFrames, "128".into());
        config.set(ConfigKey::AudioGraphChannels, "16".into());
        let state = AudioDeviceState::from_config(Some(&config));
        assert_eq!(state.want_output, AudioDevice::Named("ES-9".into()));
        assert_eq!(state.want_input, None);
        assert_eq!(state.block_frames, 128);
        assert_eq!(state.graph_inputs, 16);
        assert_eq!(state.graph_outputs, 16);

        let state = AudioDeviceState::from_config(None);
        assert_eq!(state.want_output, AudioDevice::Default);
        assert_eq!(state.want_input, None);
        assert_eq!(state.block_frames, DEFAULT_BLOCK_FRAMES);
        assert_eq!(state.graph_outputs, DEFAULT_GRAPH_CHANNELS);
    }
}
