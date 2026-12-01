//! Audio for libprocessing, on bevy_seedling and Firewheel.
//! Opt-in: set `ConfigKey::AudioEnabled` to `"true"` before `init()`.

use bevy::prelude::*;

#[cfg(not(target_arch = "wasm32"))]
mod device;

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

    use crate::device::{self, AudioDeviceState};

    #[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
    pub(crate) enum AudioBackend {
        Cpal,
        #[cfg(test)]
        Mock,
    }

    pub(crate) fn build(app: &mut App, backend: AudioBackend) {
        let mut state = AudioDeviceState::from_config(app.world().get_resource::<Config>());
        // graph width is fixed at context creation
        if backend == AudioBackend::Cpal {
            state.fit_graph_to_devices();
        }

        let channels = |n: u32| ChannelCount::new(n).expect("graph width is clamped");
        let context_config = AudioContextConfig(FirewheelConfig {
            num_graph_inputs: channels(state.graph_inputs),
            num_graph_outputs: channels(state.graph_outputs),
            // default -70 dB gate would zero quiet CV
            clamp_graph_inputs_below: None,
            channel_capacity: 128,
            ..default()
        });

        app.insert_resource(AudioGraphTemplate::Empty)
            .insert_resource(context_config)
            .insert_resource(DiffRate(Duration::ZERO))
            .insert_resource(state)
            .insert_resource(backend);

        // stream is managed in `device`
        app.add_plugins(SeedlingPlugins.build().disable::<CpalPlatformPlugin>());
        app.add_systems(
            PostStartup,
            start_stream.in_set(SeedlingStartupSystems::StreamInitialization),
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
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
