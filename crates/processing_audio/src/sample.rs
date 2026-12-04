//! Sample loading and playback.

use std::path::PathBuf;

use bevy::asset::{AssetPath, LoadState, handle_internal_asset_events, io::AssetSourceId};
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy_seedling::prelude::*;

use processing_core::config::{Config, ConfigKey};
use processing_core::error::{ProcessingError, Result};

use crate::graph::AudioPorts;

#[derive(Component, Clone)]
pub struct AudioSampleHandle(pub Handle<AudioSample>);

#[derive(PoolLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct SketchPool(u64);

#[derive(Component, Clone, Copy)]
struct Sampler(u64);

#[derive(Resource, Default)]
pub(crate) struct NextSamplerId(u64);

pub(crate) fn sample_load(In(path): In<PathBuf>, world: &mut World) -> Result<Entity> {
    let has_root = world
        .get_resource::<Config>()
        .is_some_and(|c| c.get(ConfigKey::AssetRootPath).is_some());
    let asset_path = if has_root {
        AssetPath::from_path_buf(path).with_source(AssetSourceId::from("assets_directory"))
    } else {
        AssetPath::from_path_buf(path)
    };

    let handle: Handle<AudioSample> = world.resource::<AssetServer>().load(asset_path);
    loop {
        match world.resource::<AssetServer>().load_state(&handle) {
            LoadState::Loaded => break,
            LoadState::Failed(err) => {
                return Err(ProcessingError::AudioSampleLoad(err.to_string()));
            }
            _ => {
                world
                    .run_system_once(handle_internal_asset_events)
                    .map_err(|e| ProcessingError::AudioSampleLoad(e.to_string()))?;
            }
        }
    }
    Ok(world.spawn(AudioSampleHandle(handle)).id())
}

pub(crate) fn sampler_create(
    In((channels, voices)): In<(u32, usize)>,
    world: &mut World,
) -> Result<Entity> {
    let ch = NonZeroChannelCount::new(channels)
        .filter(|_| channels <= 32)
        .ok_or_else(|| {
            ProcessingError::InvalidArgument(format!(
                "samplers have 1 to 32 channels, got {channels}"
            ))
        })?;
    let voices = voices.max(1);
    let id = {
        let mut next = world.get_resource_or_init::<NextSamplerId>();
        next.0 += 1;
        next.0
    };
    let entity = world
        .spawn((
            SamplerPool(SketchPool(id)),
            SamplerConfig {
                channels: ch,
                ..default()
            },
            VolumeNodeConfig { channels: ch },
            PoolSize(voices..=voices),
            ChannelMapping::Discrete,
            NoAutoConnect,
            AudioPorts {
                inputs: 0,
                outputs: channels,
            },
            Sampler(id),
        ))
        .id();
    Ok(entity)
}

pub(crate) fn sample_play(
    In((sampler, sample, volume)): In<(Entity, Entity, f32)>,
    world: &mut World,
) -> Result<Entity> {
    let Sampler(id) = *world
        .get::<Sampler>(sampler)
        .ok_or(ProcessingError::AudioNodeNotFound)?;
    let handle = world
        .get::<AudioSampleHandle>(sample)
        .ok_or_else(|| ProcessingError::InvalidArgument("not an audio sample".into()))?
        .0
        .clone();
    let player = SamplePlayer {
        volume: Volume::Linear(volume),
        ..SamplePlayer::new(handle)
    };
    Ok(world.spawn((SketchPool(id), player)).id())
}

pub(crate) fn sample_stop(In(playback): In<Entity>, world: &mut World) -> Result<()> {
    if world.get::<SamplePlayer>(playback).is_some() {
        world.despawn(playback);
    }
    Ok(())
}
