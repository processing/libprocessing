use bevy::prelude::*;
use processing_core::error::{ProcessingError, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DestroyKind {
    Surface,
    Graphics,
    Image,
    Light,
    Geometry,
    Material,
    Buffer,
    Particles,
}

/// A destroy deferred until no recorded or queued work uses its entity.
#[derive(Component)]
pub struct PendingDestroy(DestroyKind);

impl DestroyKind {
    fn not_found(self) -> ProcessingError {
        match self {
            Self::Surface => ProcessingError::SurfaceNotFound,
            Self::Graphics => ProcessingError::GraphicsNotFound,
            Self::Image => ProcessingError::ImageNotFound,
            Self::Light => ProcessingError::LightNotFound,
            Self::Geometry => ProcessingError::GeometryNotFound,
            Self::Material => ProcessingError::MaterialNotFound,
            Self::Buffer => ProcessingError::BufferNotFound,
            Self::Particles => ProcessingError::ParticlesNotFound,
        }
    }

    fn matches(self, entity: EntityRef) -> bool {
        match self {
            Self::Surface => entity.contains::<crate::surface::Surface>(),
            Self::Graphics => entity.contains::<crate::graphics::Graphics>(),
            Self::Image => entity.contains::<crate::image::Image>(),
            Self::Light => entity.contains::<crate::light::ProcessingLight>(),
            Self::Geometry => entity.contains::<crate::geometry::Geometry>(),
            Self::Material => entity.contains::<crate::render::material::MaterialHandle>(),
            Self::Buffer => entity.contains::<crate::compute::Buffer>(),
            Self::Particles => entity.contains::<crate::particles::Particles>(),
        }
    }
}

fn canonical(world: &World, entity: Entity, kind: DestroyKind) -> Result<DestroyKind> {
    let entity = world.get_entity(entity).map_err(|_| kind.not_found())?;
    if !kind.matches(entity) {
        return Err(kind.not_found());
    }
    if kind == DestroyKind::Image && DestroyKind::Surface.matches(entity) {
        return Ok(DestroyKind::Surface);
    }
    Ok(kind)
}

fn destroy_now(world: &mut World, entity: Entity, kind: DestroyKind) -> Result<()> {
    match kind {
        DestroyKind::Surface => world.run_system_cached_with(crate::surface::destroy, entity),
        DestroyKind::Graphics => world.run_system_cached_with(crate::graphics::destroy, entity),
        DestroyKind::Image => world.run_system_cached_with(crate::image::destroy, entity),
        DestroyKind::Light => world.run_system_cached_with(crate::light::destroy, entity),
        DestroyKind::Geometry => world.run_system_cached_with(crate::geometry::destroy, entity),
        DestroyKind::Material => world.run_system_cached_with(crate::material::destroy, entity),
        DestroyKind::Buffer => world.run_system_cached_with(crate::compute::destroy_buffer, entity),
        DestroyKind::Particles => world.run_system_cached_with(crate::particles::destroy, entity),
    }
    .unwrap()
}

pub fn request(world: &mut World, entity: Entity, kind: DestroyKind) -> Result<()> {
    let kind = canonical(world, entity, kind)?;
    if let Some(PendingDestroy(pending)) = world.get::<PendingDestroy>(entity) {
        return if *pending == kind {
            Ok(())
        } else {
            Err(kind.not_found())
        };
    }
    if crate::access::in_use(world, entity) {
        world.entity_mut(entity).insert(PendingDestroy(kind));
        Ok(())
    } else {
        destroy_now(world, entity, kind)
    }
}

pub fn destroy_pending(world: &mut World) {
    let pending: Vec<(Entity, DestroyKind)> = world
        .query::<(Entity, &PendingDestroy)>()
        .iter(world)
        .map(|(entity, pending)| (entity, pending.0))
        .collect();
    for (entity, kind) in pending {
        if world.get::<PendingDestroy>(entity).is_none() || crate::access::in_use(world, entity) {
            continue;
        }
        world.entity_mut(entity).remove::<PendingDestroy>();
        if let Err(error) = destroy_now(world, entity, kind) {
            debug!("deferred destroy failed: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        access::QueuedAccess,
        light::{LightOf, ProcessingLight},
        render::command::{CommandBuffer, DrawCommand, LightKind},
    };

    #[derive(Component)]
    struct Thing;

    fn world() -> World {
        let mut world = World::new();
        world.init_resource::<QueuedAccess>();
        world.init_resource::<crate::access::ClosedUsers>();
        world
    }

    fn light(world: &mut World) -> Entity {
        let owner = world.spawn_empty().id();
        world
            .spawn((
                ProcessingLight(LightKind::Directional {
                    color: Color::WHITE,
                    illuminance: 1.0,
                }),
                LightOf(owner),
            ))
            .id()
    }

    fn drawing(world: &mut World, entity: Entity) -> Entity {
        let mut buffer = CommandBuffer::new();
        buffer.push(DrawCommand::Geometry(entity));
        world.spawn(buffer).id()
    }

    #[test]
    fn nothing_uses_an_entity_no_command_refers_to() {
        let mut world = world();
        world.spawn(CommandBuffer::new());
        let thing = world.spawn(Thing).id();
        assert!(!crate::access::in_use(&mut world, thing));
    }

    #[test]
    fn recorded_commands_use_what_they_refer_to() {
        let mut world = world();
        let thing = world.spawn(Thing).id();
        let graphics = drawing(&mut world, thing);
        assert!(crate::access::in_use(&mut world, thing));

        world.get_mut::<CommandBuffer>(graphics).unwrap().clear();
        assert!(!crate::access::in_use(&mut world, thing));
    }

    #[test]
    fn unrelated_commands_do_not_use_an_entity() {
        let mut world = world();
        let other = world.spawn(Thing).id();
        drawing(&mut world, other);
        let thing = world.spawn(Thing).id();
        assert!(!crate::access::in_use(&mut world, thing));
    }

    #[test]
    fn a_pending_destroy_waits_then_runs() {
        let mut world = world();
        let light = light(&mut world);
        let graphics = drawing(&mut world, light);

        request(&mut world, light, DestroyKind::Light).unwrap();
        destroy_pending(&mut world);
        assert!(world.get_entity(light).is_ok());

        world.get_mut::<CommandBuffer>(graphics).unwrap().clear();
        destroy_pending(&mut world);
        assert!(world.get_entity(light).is_err());
    }

    #[test]
    fn a_destroy_of_the_wrong_kind_is_rejected() {
        let mut world = world();
        let light = light(&mut world);
        drawing(&mut world, light);

        assert!(request(&mut world, light, DestroyKind::Buffer).is_err());
        request(&mut world, light, DestroyKind::Light).unwrap();
        assert!(request(&mut world, light, DestroyKind::Light).is_ok());
        assert!(world.get::<PendingDestroy>(light).is_some());
    }

    #[test]
    fn a_destroy_of_a_missing_entity_is_rejected() {
        let mut world = world();
        let light = light(&mut world);
        world.despawn(light);
        assert!(request(&mut world, light, DestroyKind::Light).is_err());
    }
}
