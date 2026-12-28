use bevy::prelude::*;

use super::uses;
use crate::{graphics::SurfaceOwner, render::command::CommandBuffer};

/// How many times an entity's contents may have been written.
#[derive(Component, Default)]
pub struct Writes(pub u64);

pub(crate) fn wrote(world: &mut World, entity: Entity) {
    if let Some(mut writes) = world.get_mut::<Writes>(entity) {
        writes.0 += 1;
    } else if let Ok(mut entity) = world.get_entity_mut(entity) {
        entity.insert(Writes(1));
    }
}

/// The write counts of `entity` and everything it reads from.
pub fn changes(world: &World, entity: Entity) -> Vec<(Entity, u64)> {
    let mut counts = vec![(entity, count(world, entity))];
    uses(world, entity, &mut |dep| {
        if let Some(entity) = dep.entity {
            let entity = world
                .get::<SurfaceOwner>(entity)
                .map_or(entity, SurfaceOwner::graphics);
            counts.push((entity, count(world, entity)));
        }
    });
    counts.sort();
    counts.dedup();
    counts
}

fn count(world: &World, entity: Entity) -> u64 {
    match world.get::<CommandBuffer>(entity) {
        Some(buffer) => buffer.changes,
        None => world.get::<Writes>(entity).map_or(0, |writes| writes.0),
    }
}
