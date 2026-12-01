//! Opt-in audio on bevy_seedling and Firewheel.
//!
//! Set `ConfigKey::AudioEnabled` to `"true"` before `init()`. No implicit
//! mixing, limiting, DC blocking or gating.

use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
mod device;
#[cfg(not(target_arch = "wasm32"))]
mod graph;
#[cfg(not(target_arch = "wasm32"))]
mod patchbay;
#[cfg(not(target_arch = "wasm32"))]
mod sample;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

/// No-op unless audio is enabled. Add after `Config` is inserted.
pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    #[cfg(not(target_arch = "wasm32"))]
    fn build(&self, app: &mut App) {
        use processing_core::config::{Config, ConfigKey};

        let enabled = app
            .world()
            .get_resource::<Config>()
            .and_then(|c| c.get(ConfigKey::AudioEnabled))
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
        if enabled {
            native::build(app, native::AudioBackend::Cpal);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn build(&self, _app: &mut App) {}
}

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use std::path::PathBuf;
    use std::time::Duration;

    use bevy::prelude::*;
    use bevy_seedling::context::{AudioContextConfig, SampleRate};
    use bevy_seedling::node::DiffRate;
    use bevy_seedling::platform::cpal::CpalPlatformPlugin;
    use bevy_seedling::prelude::*;

    use processing_core::app_mut;
    use processing_core::config::Config;
    use processing_core::error::{ProcessingError, Result};

    pub use crate::device::{AudioDevice, AudioEvent, AudioInfo, AudioStatus, parse_device};
    pub use crate::graph::{AudioNodeKind, AudioPorts};
    pub use crate::patchbay::AudioJackLevels;

    use crate::device::{self, AudioDeviceState};
    use crate::{graph, patchbay, sample};

    #[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum AudioBackend {
        Cpal,
        #[cfg(test)]
        Mock,
    }

    pub(crate) fn build(app: &mut App, backend: AudioBackend) {
        let mut state = AudioDeviceState::from_config(app.world().get_resource::<Config>());
        if backend == AudioBackend::Cpal {
            state.fit_graph_to_devices();
        }

        let channels = |n: u32| ChannelCount::new(n).expect("graph width is clamped");
        let context_config = AudioContextConfig(FirewheelConfig {
            num_graph_inputs: channels(state.graph_inputs),
            num_graph_outputs: channels(state.graph_outputs),
            // disable gate so quiet CV isn't zeroed
            clamp_graph_inputs_below: None,
            channel_capacity: 128,
            ..default()
        });

        app.insert_resource(AudioGraphTemplate::Empty)
            .insert_resource(context_config)
            .insert_resource(DiffRate(Duration::ZERO))
            .insert_resource(state)
            .insert_resource(backend)
            .init_resource::<sample::NextSamplerId>();

        app.add_plugins(SeedlingPlugins.build().disable::<CpalPlatformPlugin>());
        graph::register_nodes(app);
        app.add_systems(
            PostStartup,
            (
                start_stream.in_set(SeedlingStartupSystems::StreamInitialization),
                graph::tag_graph_io.after(SeedlingStartupSystems::StreamInitialization),
            ),
        );

        if backend == AudioBackend::Cpal {
            app.add_systems(
                Last,
                device::manage_stream.after(SeedlingSystems::PollStream),
            );
        }
    }

    fn start_stream(world: &mut World) {
        match *world.resource::<AudioBackend>() {
            AudioBackend::Cpal => device::start_stream(world),
            #[cfg(test)]
            AudioBackend::Mock => crate::tests::start_mock_stream(world),
        }
    }

    fn with_world<T>(f: impl FnOnce(&mut World) -> Result<T>) -> Result<T> {
        app_mut(|app| f(app.world_mut()))
    }

    fn with_audio<T>(f: impl FnOnce(&mut World) -> Result<T>) -> Result<T> {
        with_world(|world| {
            if !world.contains_resource::<AudioDeviceState>() {
                return Err(ProcessingError::AudioNotEnabled);
            }
            f(world)
        })
    }

    fn reconfigure(f: impl FnOnce(&mut AudioDeviceState)) -> Result<()> {
        with_audio(|world| {
            f(&mut world.resource_mut::<AudioDeviceState>());
            device::manage_restart_now(world);
            Ok(())
        })
    }

    pub fn audio_list_output_devices() -> Result<Vec<String>> {
        Ok(device::list_devices(false))
    }

    pub fn audio_list_input_devices() -> Result<Vec<String>> {
        Ok(device::list_devices(true))
    }

    pub fn audio_set_output_device(device: AudioDevice) -> Result<()> {
        device::check_device_exists(&device, false)?;
        reconfigure(|s| s.want_output = device)
    }

    pub fn audio_set_output_device_index(index: usize) -> Result<()> {
        audio_set_output_device(device::device_by_index(index, false)?)
    }

    pub fn audio_set_input_device(device: Option<AudioDevice>) -> Result<()> {
        if let Some(device) = &device {
            device::check_device_exists(device, true)?;
        }
        reconfigure(|s| s.want_input = device)
    }

    pub fn audio_set_input_device_index(index: usize) -> Result<()> {
        audio_set_input_device(Some(device::device_by_index(index, true)?))
    }

    /// Changing it stops playing samples.
    pub fn audio_set_sample_rate(rate: Option<u32>) -> Result<()> {
        reconfigure(|s| s.sample_rate = rate)
    }

    pub fn audio_set_block_frames(frames: u32) -> Result<()> {
        reconfigure(|s| s.block_frames = frames.max(16))
    }

    pub fn audio_restart() -> Result<()> {
        reconfigure(|_| {})
    }

    pub fn audio_status() -> Result<AudioStatus> {
        with_audio(|world| Ok(world.resource::<AudioDeviceState>().status()))
    }

    pub fn audio_info() -> Result<AudioInfo> {
        with_audio(|world| {
            let rate = world.get_resource::<SampleRate>().map(|r| r.get().get());
            Ok(world.resource::<AudioDeviceState>().info(rate))
        })
    }

    pub fn audio_events() -> Result<Vec<AudioEvent>> {
        with_audio(|world| Ok(world.resource_mut::<AudioDeviceState>().drain_events()))
    }

    pub fn audio_input() -> Result<Entity> {
        with_audio(graph::graph_input)
    }

    pub fn audio_output() -> Result<Entity> {
        with_audio(graph::graph_output)
    }

    /// `channels` is ignored by fixed-width nodes.
    pub fn audio_node_create(kind: AudioNodeKind, channels: u32) -> Result<Entity> {
        with_audio(|world| graph::node_create(In((kind, channels)), world))
    }

    pub fn audio_node_destroy(node: Entity) -> Result<()> {
        with_audio(|world| graph::node_destroy(In(node), world))
    }

    pub fn audio_node_ports(node: Entity) -> Result<AudioPorts> {
        with_audio(|world| {
            world
                .get::<AudioPorts>(node)
                .copied()
                .ok_or(processing_core::error::ProcessingError::AudioNodeNotFound)
        })
    }

    /// Gains are linear.
    pub fn audio_node_set(node: Entity, param: &str, value: f32) -> Result<()> {
        with_audio(|world| graph::node_set(In((node, param.to_string(), value)), world))
    }

    /// e.g. `"filter_type"`, `"Highpass"`.
    pub fn audio_node_set_variant(node: Entity, param: &str, variant: &str) -> Result<()> {
        with_audio(|world| {
            graph::node_set_variant(In((node, param.to_string(), variant.to_string())), world)
        })
    }

    pub fn audio_node_get(node: Entity, param: &str) -> Result<f32> {
        with_audio(|world| graph::node_get(In((node, param.to_string())), world))
    }

    /// One `(src_port, dst_port)` pair per wire.
    pub fn audio_connect(src: Entity, dst: Entity, ports: &[(u32, u32)]) -> Result<()> {
        with_audio(|world| graph::connect(In((src, dst, ports.to_vec())), world))
    }

    pub fn audio_connect_channel(
        src: Entity,
        src_port: u32,
        dst: Entity,
        dst_port: u32,
    ) -> Result<()> {
        audio_connect(src, dst, &[(src_port, dst_port)])
    }

    pub fn audio_disconnect(src: Entity, dst: Entity, ports: &[(u32, u32)]) -> Result<()> {
        with_audio(|world| graph::disconnect(In((src, dst, ports.to_vec())), world))
    }

    /// Meter peak level as linear amplitude (0..1).
    pub fn audio_meter_level(meter: Entity) -> Result<f32> {
        with_audio(|world| graph::meter_level(In(meter), world))
    }

    /// Input jack for `channel`.
    pub fn audio_jack_input(channel: u32) -> Result<Entity> {
        with_audio(|world| patchbay::jack_input(In(channel), world))
    }

    /// Output jack for `channel`.
    pub fn audio_jack_output(channel: u32) -> Result<Entity> {
        with_audio(|world| patchbay::jack_output(In(channel), world))
    }

    /// Peak level of every input and output jack.
    pub fn audio_jack_levels() -> Result<AudioJackLevels> {
        with_audio(patchbay::jack_levels)
    }

    pub fn audio_sample_load(path: impl Into<PathBuf>) -> Result<Entity> {
        let path = path.into();
        with_audio(|world| sample::sample_load(In(path), world))
    }

    pub fn audio_sampler_create(channels: u32, voices: usize) -> Result<Entity> {
        with_audio(|world| sample::sampler_create(In((channels, voices)), world))
    }

    pub fn audio_sample_play(sampler: Entity, sample: Entity, volume: f32) -> Result<Entity> {
        with_audio(|world| sample::sample_play(In((sampler, sample, volume)), world))
    }

    pub fn audio_sample_stop(playback: Entity) -> Result<()> {
        with_audio(|world| sample::sample_stop(In(playback), world))
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
