use bevy::{platform::collections::HashSet, prelude::*};

use super::{AccessSet, ResourceId};
use crate::render::command::{CommandBuffer, Read};

/// Resources read and written by passes queued for the next update.
#[derive(Resource, Default)]
pub struct QueuedAccess {
    reads: HashSet<ResourceId>,
    writes: HashSet<ResourceId>,
    /// Resources written by GPU work, excluding CPU copies.
    gpu_writes: HashSet<ResourceId>,
}

impl QueuedAccess {
    pub fn record(&mut self, set: &AccessSet) {
        self.record_copy(set);
        self.gpu_writes.extend(set.written());
    }

    pub fn record_copy(&mut self, set: &AccessSet) {
        self.reads.extend(set.ids());
        self.writes.extend(set.written());
    }

    pub fn take_gpu_writes(&mut self) -> HashSet<ResourceId> {
        self.reads.clear();
        self.writes.clear();
        std::mem::take(&mut self.gpu_writes)
    }

    pub(super) fn reads(&self, id: &ResourceId) -> bool {
        self.reads.contains(id)
    }

    pub(super) fn writes(&self, id: &ResourceId) -> bool {
        self.writes.contains(id)
    }

    pub(super) fn computes(&self, id: &ResourceId) -> bool {
        self.gpu_writes.contains(id)
    }
}

/// Records the accesses of a pass of `graphics` with starting style `carried`.
pub(crate) fn queue_pass(
    world: &mut World,
    graphics: Entity,
    carried: Vec<Entity>,
    presents: bool,
) {
    let Some(buffer) = world.get::<CommandBuffer>(graphics) else {
        return;
    };
    let mut set = AccessSet::default();
    for &entity in &carried {
        set.uses(world, entity);
    }
    for (&entity, &read) in &buffer.references {
        if read == Read::AtRender {
            set.uses(world, entity);
        }
    }
    set.canvas(graphics);
    if presents {
        set.output(world, graphics);
    }
    world.resource_mut::<QueuedAccess>().record(&set);
    if let Some(mut buffer) = world.get_mut::<CommandBuffer>(graphics)
        && buffer.commands.is_empty()
    {
        buffer.references.clear();
    }
}
