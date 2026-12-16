use bevy::{platform::collections::HashSet, prelude::*};
use processing_core::error::Result;

use super::{AccessSet, ResourceId, carried, uses};
use crate::{graphics::SurfaceOwner, render::command::CommandBuffer};

/// Resources whose recorded users are closed, valid until recorded dependencies change.
#[derive(Resource, Default)]
pub(crate) struct ClosedUsers(HashSet<ResourceId>);

impl ClosedUsers {
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

pub(crate) fn dependencies_changed(world: &mut World) {
    world.resource_mut::<ClosedUsers>().clear();
}

pub(crate) fn forget_closed_users(mut closed: ResMut<ClosedUsers>) {
    closed.clear();
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Touch {
    Any,
    Write,
}

type Targets = (HashSet<ResourceId>, Option<Entity>, Touch);

fn users(
    InRef((targets, except, touch)): InRef<Targets>,
    world: &World,
    buffers: Query<(Entity, &CommandBuffer)>,
) -> Vec<Entity> {
    buffers
        .iter()
        .filter(|&(graphics, buffer)| {
            Some(graphics) != *except && touches(world, graphics, buffer, targets, *touch)
        })
        .map(|(graphics, _)| graphics)
        .collect()
}

fn any_user(
    InRef(targets): InRef<HashSet<ResourceId>>,
    world: &World,
    buffers: Query<(Entity, &CommandBuffer)>,
) -> bool {
    buffers
        .iter()
        .any(|(graphics, buffer)| touches(world, graphics, buffer, targets, Touch::Any))
}

fn touches(
    world: &World,
    graphics: Entity,
    buffer: &CommandBuffer,
    targets: &HashSet<ResourceId>,
    touch: Touch,
) -> bool {
    if buffer.commands.is_empty() || targets.is_empty() {
        return false;
    }
    let mut found = false;
    let mut check = |entity| {
        uses(world, entity, &mut |dep| {
            found |= (dep.writes || touch == Touch::Any) && targets.contains(&dep.id);
        })
    };
    for &referenced in buffer.references.keys() {
        check(referenced);
    }
    carried(world, graphics, check);
    found
}

fn recorded_users(world: &mut World, targets: &Targets) -> Vec<Entity> {
    world.run_system_cached_with(users, targets).unwrap()
}

fn close_all(app: &mut App, graphics: Vec<Entity>) -> Result<()> {
    for graphics in graphics {
        crate::graphics::close(app, graphics)?;
    }
    Ok(())
}

pub fn close_dependencies(app: &mut App, set: &AccessSet) -> Result<()> {
    let world = app.world();
    let closed = &world.resource::<ClosedUsers>().0;
    let pending: HashSet<ResourceId> = set.ids().filter(|id| !closed.contains(id)).collect();
    if pending.is_empty() {
        return Ok(());
    }
    let owners: Vec<Entity> = set
        .iter()
        .filter(|dep| pending.contains(&dep.id))
        .filter_map(|dep| world.get::<SurfaceOwner>(dep.entity?))
        .map(SurfaceOwner::graphics)
        .collect();
    close_all(app, owners)?;
    let targets = (pending, None, Touch::Any);
    let users = recorded_users(app.world_mut(), &targets);
    close_all(app, users)?;
    app.world_mut()
        .resource_mut::<ClosedUsers>()
        .0
        .extend(targets.0);
    Ok(())
}

pub(crate) fn close_writers(app: &mut App, set: &AccessSet) -> Result<()> {
    let writers = recorded_users(app.world_mut(), &(set.ids().collect(), None, Touch::Write));
    close_all(app, writers)
}

pub(crate) fn recorded(world: &mut World, set: &AccessSet) -> bool {
    world
        .run_system_cached_with(any_user, &set.ids().collect())
        .unwrap()
}

fn graphics_ids(world: &World, graphics: Entity) -> HashSet<ResourceId> {
    let mut set = AccessSet::default();
    set.canvas(graphics);
    set.output(world, graphics);
    set.ids().collect()
}

pub fn close_graphics_users(app: &mut App, graphics: Entity) -> Result<()> {
    let targets = graphics_ids(app.world(), graphics);
    let users = recorded_users(app.world_mut(), &(targets, Some(graphics), Touch::Any));
    close_all(app, users)
}

pub(crate) fn close_readers(app: &mut App, graphics: Entity) -> Result<()> {
    let closed = &app.world().resource::<ClosedUsers>().0;
    let mut pending = graphics_ids(app.world(), graphics);
    pending.retain(|id| !closed.contains(id));
    if pending.is_empty() {
        return Ok(());
    }
    let targets = (pending, Some(graphics), Touch::Any);
    let users = recorded_users(app.world_mut(), &targets);
    close_all(app, users)?;
    app.world_mut()
        .resource_mut::<ClosedUsers>()
        .0
        .extend(targets.0);
    Ok(())
}
