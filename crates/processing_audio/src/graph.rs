//! Audio node graph with explicit port routing; no implicit up/down-mixing.

use bevy::prelude::*;
use bevy::reflect::enums::{DynamicEnum, DynamicVariant};
use bevy::reflect::{GetPath, PartialReflect, TypeInfo};
use bevy_seedling::firewheel::dsp::mix::Mix;
use bevy_seedling::node::AudioState;
use bevy_seedling::prelude::*;

use processing_core::error::{ProcessingError, Result};

use crate::device::AudioDeviceState;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioNodeKind {
    Volume,
    VolumePan,
    Mix,
    Svf,
    Lowpass,
    Highpass,
    Bandpass,
    Freeverb,
    WhiteNoise,
    PinkNoise,
    /// 1x1 peak meter; passes signal through.
    Meter,
}

/// Supported filter widths.
pub const MAX_FILTER_CHANNELS: u32 = 8;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioPorts {
    pub inputs: u32,
    pub outputs: u32,
}

/// Concrete node type, for parameter lookup.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct AudioNodeType {
    kind: AudioNodeKind,
    channels: u32,
}

impl AudioNodeKind {
    pub fn ports(self, channels: u32) -> AudioPorts {
        let (inputs, outputs) = match self {
            AudioNodeKind::Volume
            | AudioNodeKind::Svf
            | AudioNodeKind::Lowpass
            | AudioNodeKind::Highpass
            | AudioNodeKind::Bandpass => (channels, channels),
            AudioNodeKind::Mix => (channels * 2, channels),
            AudioNodeKind::VolumePan | AudioNodeKind::Freeverb => (2, 2),
            AudioNodeKind::WhiteNoise | AudioNodeKind::PinkNoise => (0, 1),
            AudioNodeKind::Meter => (1, 1),
        };
        AudioPorts { inputs, outputs }
    }

    fn check_channels(self, channels: u32) -> Result<u32> {
        let max = match self {
            AudioNodeKind::Svf
            | AudioNodeKind::Lowpass
            | AudioNodeKind::Highpass
            | AudioNodeKind::Bandpass => MAX_FILTER_CHANNELS,
            AudioNodeKind::Volume | AudioNodeKind::Mix => 32,
            // fixed width; `channels` is ignored
            _ => return Ok(1),
        };
        if (1..=max).contains(&channels) {
            Ok(channels)
        } else {
            Err(ProcessingError::InvalidArgument(format!(
                "{self:?} supports 1 to {max} channels, got {channels}"
            )))
        }
    }
}

macro_rules! for_channels {
    ($channels:expr, |$n:ident| $body:expr) => {
        match $channels {
            1 => {
                const $n: usize = 1;
                $body
            }
            2 => {
                const $n: usize = 2;
                $body
            }
            3 => {
                const $n: usize = 3;
                $body
            }
            4 => {
                const $n: usize = 4;
                $body
            }
            5 => {
                const $n: usize = 5;
                $body
            }
            6 => {
                const $n: usize = 6;
                $body
            }
            7 => {
                const $n: usize = 7;
                $body
            }
            8 => {
                const $n: usize = 8;
                $body
            }
            _ => unreachable!("channel count checked on creation"),
        }
    };
}

/// Register mono and multichannel filters.
pub(crate) fn register_nodes(app: &mut App) {
    fn widths<const N: usize>(app: &mut App) {
        app.register_node::<SvfNode<N>>()
            .register_node::<FastLowpassNode<N>>()
            .register_node::<FastHighpassNode<N>>()
            .register_node::<FastBandpassNode<N>>();
    }
    widths::<1>(app);
    widths::<3>(app);
    widths::<4>(app);
    widths::<5>(app);
    widths::<6>(app);
    widths::<7>(app);
    widths::<8>(app);

    // seedling registers only the stereo meter
    app.register_node::<PeakMeterNode<1>>()
        .register_node_state::<PeakMeterNode<1>, PeakMeterState<1>>();
}

fn nonzero(channels: u32) -> NonZeroChannelCount {
    NonZeroChannelCount::new(channels).expect("channel count checked on creation")
}

pub(crate) fn node_create(
    In((kind, channels)): In<(AudioNodeKind, u32)>,
    world: &mut World,
) -> Result<Entity> {
    let channels = kind.check_channels(channels)?;
    let common = (
        ChannelMapping::Discrete,
        // nothing auto-routes to `MainBus`
        NoAutoConnect,
        kind.ports(channels),
        AudioNodeType { kind, channels },
    );
    let mut entity = world.spawn(common);
    let ch = nonzero(channels);
    match kind {
        AudioNodeKind::Volume => {
            entity.insert((VolumeNode::default(), VolumeNodeConfig { channels: ch }));
        }
        AudioNodeKind::VolumePan => {
            entity.insert(VolumePanNode::default());
        }
        AudioNodeKind::Mix => {
            entity.insert((MixNode::default(), MixNodeConfig { channels: ch }));
        }
        AudioNodeKind::Svf => for_channels!(channels, |N| {
            entity.insert(SvfNode::<N>::default());
        }),
        AudioNodeKind::Lowpass => for_channels!(channels, |N| {
            entity.insert(FastLowpassNode::<N>::default());
        }),
        AudioNodeKind::Highpass => for_channels!(channels, |N| {
            entity.insert(FastHighpassNode::<N>::default());
        }),
        AudioNodeKind::Bandpass => for_channels!(channels, |N| {
            entity.insert(FastBandpassNode::<N>::default());
        }),
        AudioNodeKind::Freeverb => {
            entity.insert(FreeverbNode::default());
        }
        AudioNodeKind::WhiteNoise => {
            entity.insert(WhiteNoiseGenNode::default());
        }
        AudioNodeKind::PinkNoise => {
            entity.insert(PinkNoiseGenNode::default());
        }
        AudioNodeKind::Meter => {
            entity.insert(PeakMeterNode::<1> { enabled: true });
        }
    }
    Ok(entity.id())
}

/// Peak meter level as linear amplitude (0..1).
pub(crate) fn meter_level(In(node): In<Entity>, world: &mut World) -> Result<f32> {
    match world.get::<AudioNodeType>(node) {
        Some(ty) if ty.kind == AudioNodeKind::Meter => {}
        _ => {
            return Err(ProcessingError::InvalidArgument(
                "not an AudioNodeKind::Meter node".into(),
            ));
        }
    }
    let Some(state) = world.get::<AudioState<PeakMeterState<1>>>(node) else {
        return Ok(0.0);
    };
    let [db] = state.0.peak_gain_db(-120.0);
    Ok(if db.is_finite() {
        10f32.powf(db / 20.0)
    } else {
        0.0
    })
}

pub(crate) fn node_destroy(In(node): In<Entity>, world: &mut World) -> Result<()> {
    if world.get::<AudioNodeType>(node).is_none() {
        return Err(ProcessingError::AudioNodeNotFound);
    }
    world.despawn(node);
    Ok(())
}

/// Reflect params, marking them changed.
fn with_params<T>(
    world: &mut World,
    node: Entity,
    f: impl FnOnce(&mut dyn Reflect) -> Result<T>,
) -> Result<T> {
    let ty = *world
        .get::<AudioNodeType>(node)
        .ok_or(ProcessingError::AudioNodeNotFound)?;

    fn get<'w, C: Component<Mutability = bevy::ecs::component::Mutable> + Reflect>(
        world: &'w mut World,
        node: Entity,
    ) -> Result<Mut<'w, C>> {
        world
            .get_mut::<C>(node)
            .ok_or(ProcessingError::AudioNodeNotFound)
    }

    match ty.kind {
        AudioNodeKind::Volume => f(get::<VolumeNode>(world, node)?.as_mut()),
        AudioNodeKind::VolumePan => f(get::<VolumePanNode>(world, node)?.as_mut()),
        AudioNodeKind::Mix => f(get::<MixNode>(world, node)?.as_mut()),
        AudioNodeKind::Freeverb => f(get::<FreeverbNode>(world, node)?.as_mut()),
        AudioNodeKind::WhiteNoise => f(get::<WhiteNoiseGenNode>(world, node)?.as_mut()),
        AudioNodeKind::PinkNoise => f(get::<PinkNoiseGenNode>(world, node)?.as_mut()),
        AudioNodeKind::Meter => f(get::<PeakMeterNode<1>>(world, node)?.as_mut()),
        AudioNodeKind::Svf => {
            for_channels!(ty.channels, |N| f(get::<SvfNode<N>>(world, node)?.as_mut()))
        }
        AudioNodeKind::Lowpass => for_channels!(ty.channels, |N| f(get::<FastLowpassNode<N>>(
            world, node
        )?
        .as_mut())),
        AudioNodeKind::Highpass => for_channels!(ty.channels, |N| f(get::<FastHighpassNode<N>>(
            world, node
        )?
        .as_mut())),
        AudioNodeKind::Bandpass => for_channels!(ty.channels, |N| f(get::<FastBandpassNode<N>>(
            world, node
        )?
        .as_mut())),
    }
}

fn field<'a>(params: &'a mut dyn Reflect, param: &str) -> Result<&'a mut dyn PartialReflect> {
    params
        .reflect_path_mut(param)
        .map_err(|_| ProcessingError::AudioParamNotFound(param.to_string()))
}

/// `Volume` is linear, `Mix` is 0..1, `bool` is non-zero.
pub(crate) fn set_number(field: &mut dyn PartialReflect, value: f32) -> bool {
    if let Some(f) = field.try_downcast_mut::<f32>() {
        *f = value;
    } else if let Some(f) = field.try_downcast_mut::<f64>() {
        *f = value as f64;
    } else if let Some(v) = field.try_downcast_mut::<Volume>() {
        *v = Volume::Linear(value);
    } else if let Some(m) = field.try_downcast_mut::<Mix>() {
        *m = Mix::new(value.clamp(0.0, 1.0));
    } else if let Some(b) = field.try_downcast_mut::<bool>() {
        *b = value != 0.0;
    } else {
        return false;
    }
    true
}

pub(crate) fn node_set(
    In((node, param, value)): In<(Entity, String, f32)>,
    world: &mut World,
) -> Result<()> {
    with_params(world, node, |params| {
        if set_number(field(params, &param)?, value) {
            Ok(())
        } else {
            Err(ProcessingError::InvalidArgument(format!(
                "{param:?} is not a number; try audio_node_set_variant"
            )))
        }
    })
}

/// Case-insensitive unit variant name.
pub(crate) fn set_variant(
    field: &mut dyn PartialReflect,
    variant: &str,
) -> std::result::Result<(), String> {
    let Some(TypeInfo::Enum(info)) = field.get_represented_type_info() else {
        return Err("is not an enum".into());
    };
    let Some(name) = info
        .variant_names()
        .iter()
        .find(|n| n.eq_ignore_ascii_case(variant))
    else {
        return Err(format!(
            "has no variant {variant:?}; expected one of {}",
            info.variant_names().join(", ")
        ));
    };
    field
        .try_apply(&DynamicEnum::new(*name, DynamicVariant::Unit))
        .map_err(|e| e.to_string())
}

pub(crate) fn node_set_variant(
    In((node, param, variant)): In<(Entity, String, String)>,
    world: &mut World,
) -> Result<()> {
    with_params(world, node, |params| {
        set_variant(field(params, &param)?, &variant)
            .map_err(|e| ProcessingError::InvalidArgument(format!("{param:?} {e}")))
    })
}

pub(crate) fn node_get(In((node, param)): In<(Entity, String)>, world: &mut World) -> Result<f32> {
    with_params(world, node, |params| {
        let field = field(params, &param)?;
        if let Some(f) = field.try_downcast_ref::<f32>() {
            Ok(*f)
        } else if let Some(f) = field.try_downcast_ref::<f64>() {
            Ok(*f as f32)
        } else if let Some(v) = field.try_downcast_ref::<Volume>() {
            Ok(v.linear())
        } else if let Some(m) = field.try_downcast_ref::<Mix>() {
            Ok(m.get())
        } else if let Some(b) = field.try_downcast_ref::<bool>() {
            Ok(if *b { 1.0 } else { 0.0 })
        } else {
            Err(ProcessingError::InvalidArgument(format!(
                "{param:?} is not a number"
            )))
        }
    })
}

pub(crate) fn tag_graph_io(
    mut commands: Commands,
    state: Res<AudioDeviceState>,
    input: Query<Entity, (With<AudioGraphInput>, Without<AudioPorts>)>,
    output: Query<Entity, (With<AudioGraphOutput>, Without<AudioPorts>)>,
) {
    for e in &input {
        commands.entity(e).insert(AudioPorts {
            inputs: 0,
            outputs: state.graph_inputs,
        });
    }
    for e in &output {
        commands.entity(e).insert(AudioPorts {
            inputs: state.graph_outputs,
            outputs: 0,
        });
    }
}

pub(crate) fn graph_input(world: &mut World) -> Result<Entity> {
    world
        .query_filtered::<Entity, With<AudioGraphInput>>()
        .single(world)
        .map_err(|_| ProcessingError::AudioNodeNotFound)
}

pub(crate) fn graph_output(world: &mut World) -> Result<Entity> {
    world
        .query_filtered::<Entity, With<AudioGraphOutput>>()
        .single(world)
        .map_err(|_| ProcessingError::AudioNodeNotFound)
}

pub(crate) fn ports_of(world: &World, node: Entity) -> Result<AudioPorts> {
    world
        .get::<AudioPorts>(node)
        .copied()
        .ok_or(ProcessingError::AudioNodeNotFound)
}

pub(crate) fn check_ports(src: AudioPorts, dst: AudioPorts, ports: &[(u32, u32)]) -> Result<()> {
    if ports.is_empty() {
        return Err(ProcessingError::InvalidArgument(
            "no ports given; pass (src_port, dst_port) pairs".into(),
        ));
    }
    for &(out, inp) in ports {
        if out >= src.outputs {
            return Err(ProcessingError::AudioPortOutOfRange {
                side: "source outputs",
                port: out,
                count: src.outputs,
            });
        }
        if inp >= dst.inputs {
            return Err(ProcessingError::AudioPortOutOfRange {
                side: "destination inputs",
                port: inp,
                count: dst.inputs,
            });
        }
    }
    Ok(())
}

pub(crate) fn connect(
    In((src, dst, ports)): In<(Entity, Entity, Vec<(u32, u32)>)>,
    world: &mut World,
) -> Result<()> {
    check_ports(ports_of(world, src)?, ports_of(world, dst)?, &ports)?;
    world.commands().entity(src).connect_with(dst, &ports);
    world.flush();
    Ok(())
}

pub(crate) fn disconnect(
    In((src, dst, ports)): In<(Entity, Entity, Vec<(u32, u32)>)>,
    world: &mut World,
) -> Result<()> {
    check_ports(ports_of(world, src)?, ports_of(world, dst)?, &ports)?;
    world.commands().entity(src).disconnect_with(dst, &ports);
    world.flush();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_counts_per_kind() {
        assert_eq!(
            AudioNodeKind::Svf.ports(3),
            AudioPorts {
                inputs: 3,
                outputs: 3
            }
        );
        assert_eq!(
            AudioNodeKind::Mix.ports(2),
            AudioPorts {
                inputs: 4,
                outputs: 2
            }
        );
        assert_eq!(
            AudioNodeKind::WhiteNoise.ports(5),
            AudioPorts {
                inputs: 0,
                outputs: 1
            }
        );
        assert!(AudioNodeKind::Svf.check_channels(9).is_err());
        assert!(AudioNodeKind::Lowpass.check_channels(0).is_err());
    }

    #[test]
    fn rejects_out_of_range_ports() {
        let eight = AudioPorts {
            inputs: 8,
            outputs: 8,
        };
        let mono = AudioPorts {
            inputs: 1,
            outputs: 1,
        };
        assert!(check_ports(eight, mono, &[(7, 0)]).is_ok());
        assert!(matches!(
            check_ports(eight, mono, &[(8, 0)]),
            Err(ProcessingError::AudioPortOutOfRange { port: 8, .. })
        ));
        assert!(matches!(
            check_ports(eight, mono, &[(0, 1)]),
            Err(ProcessingError::AudioPortOutOfRange { port: 1, .. })
        ));
        assert!(check_ports(eight, mono, &[]).is_err());
    }

    #[test]
    fn sets_numbers_and_variants_by_reflection() {
        let mut svf = SvfNode::<1>::default();
        let params: &mut dyn Reflect = &mut svf;
        assert!(set_number(
            params.reflect_path_mut("cutoff_hz").unwrap(),
            440.0
        ));
        assert!(set_number(params.reflect_path_mut("gain").unwrap(), 0.5));
        set_variant(params.reflect_path_mut("filter_type").unwrap(), "highpass").unwrap();
        assert!(set_variant(params.reflect_path_mut("filter_type").unwrap(), "nope").is_err());
        assert_eq!(svf.cutoff_hz, 440.0);
        assert_eq!(svf.gain, Volume::Linear(0.5));
        assert_eq!(
            svf.filter_type,
            bevy_seedling::firewheel::nodes::svf::SvfType::Highpass
        );

        let mut mix = MixNode::default();
        let params: &mut dyn Reflect = &mut mix;
        assert!(set_number(params.reflect_path_mut("mix").unwrap(), 0.25));
        assert_eq!(mix.mix.get(), 0.25);
    }
}
