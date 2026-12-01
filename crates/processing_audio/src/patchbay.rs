//! Metered input/output jacks, one per graph channel.

use bevy::prelude::*;

use processing_core::error::{ProcessingError, Result};

use crate::graph::{self, AudioNodeKind};

#[derive(Resource)]
struct PatchBay {
    inputs: Vec<Entity>,
    outputs: Vec<Entity>,
}

/// Linear peak levels per jack (0..1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioJackLevels {
    pub inputs: Vec<f32>,
    pub outputs: Vec<f32>,
}

fn bay(world: &mut World) -> Result<&PatchBay> {
    if !world.contains_resource::<PatchBay>() {
        let input = graph::graph_input(world)?;
        let output = graph::graph_output(world)?;
        let ins = graph::ports_of(world, input)?.outputs;
        let outs = graph::ports_of(world, output)?.inputs;

        let mut inputs = Vec::with_capacity(ins as usize);
        for ch in 0..ins {
            let jack = graph::node_create(In((AudioNodeKind::Meter, 1)), world)?;
            graph::connect(In((input, jack, vec![(ch, 0)])), world)?;
            inputs.push(jack);
        }
        let mut outputs = Vec::with_capacity(outs as usize);
        for ch in 0..outs {
            let jack = graph::node_create(In((AudioNodeKind::Meter, 1)), world)?;
            graph::connect(In((jack, output, vec![(0, ch)])), world)?;
            outputs.push(jack);
        }
        world.insert_resource(PatchBay { inputs, outputs });
    }
    Ok(world.resource::<PatchBay>())
}

fn pick(jacks: &[Entity], channel: u32, side: &'static str) -> Result<Entity> {
    jacks
        .get(channel as usize)
        .copied()
        .ok_or(ProcessingError::AudioPortOutOfRange {
            side,
            port: channel,
            count: jacks.len() as u32,
        })
}

/// Input jack for `channel`.
pub(crate) fn jack_input(In(channel): In<u32>, world: &mut World) -> Result<Entity> {
    pick(&bay(world)?.inputs, channel, "input jacks")
}

/// Output jack for `channel`.
pub(crate) fn jack_output(In(channel): In<u32>, world: &mut World) -> Result<Entity> {
    pick(&bay(world)?.outputs, channel, "output jacks")
}

pub(crate) fn jack_levels(world: &mut World) -> Result<AudioJackLevels> {
    let (inputs, outputs) = {
        let bay = bay(world)?;
        (bay.inputs.clone(), bay.outputs.clone())
    };
    let mut levels = |jacks: Vec<Entity>| -> Result<Vec<f32>> {
        jacks
            .into_iter()
            .map(|jack| graph::meter_level(In(jack), world))
            .collect()
    };
    Ok(AudioJackLevels {
        inputs: levels(inputs)?,
        outputs: levels(outputs)?,
    })
}
