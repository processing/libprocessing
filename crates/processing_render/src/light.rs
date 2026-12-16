//! A light in Processing
//!

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::{
    camera::{Exposure, visibility::RenderLayers},
    math::Affine3A,
    prelude::*,
};

use crate::{
    error::ProcessingError,
    render::{DrawTransient, RenderState, command::LightKind},
};

pub struct LightPlugin;

impl Plugin for LightPlugin {
    fn build(&self, _app: &mut App) {}
}

/// A light, placed by its `Transform`.
#[derive(Component)]
pub struct ProcessingLight(pub LightKind);

/// The graphics a light belongs to.
#[derive(Component)]
#[relationship(relationship_target = Lights)]
pub struct LightOf(pub Entity);

/// A graphics' lights.
#[derive(Component, Default)]
#[relationship_target(relationship = LightOf, linked_spawn)]
pub struct Lights(Vec<Entity>);

/// Illuminance at which a white matte surface facing the light renders white.
fn full_illuminance() -> f32 {
    PI / Exposure::default().exposure()
}

/// Ambient brightness at which a white matte surface renders white.
fn full_ambient() -> f32 {
    // Bevy's ambient term keeps this fraction of a matte surface's color
    const AMBIENT_DIFFUSE: f32 = 0.4523;
    1.0 / (AMBIENT_DIFFUSE * Exposure::default().exposure())
}

/// Far enough that the range cut-off never shows.
const UNBOUNDED_RANGE: f32 = 1.0e6;

/// How a point or spot light dims with distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Falloff {
    /// Distance at which the light has its stated strength; `None` is the same strength everywhere.
    pub reach: Option<f32>,
    /// With a `reach`, brightness goes as `1 / distance^exponent`; 2 is physical.
    pub exponent: f32,
    /// Distance past which the light does nothing; `None` is no cut-off.
    pub range: Option<f32>,
}

impl Default for Falloff {
    fn default() -> Self {
        Self {
            reach: None,
            exponent: 2.0,
            range: None,
        }
    }
}

impl Falloff {
    /// The Bevy intensity, range and falloff exponent for a light of `strength`.
    fn resolve(&self, strength: f32) -> (f32, f32, f32) {
        let (exponent, at_reach) = match self.reach {
            Some(reach) => (self.exponent, reach.max(0.0).powf(self.exponent)),
            None => (0.0, 1.0),
        };
        // Bevy spreads `intensity` over the sphere
        let intensity = 4.0 * PI * full_illuminance() * strength * at_reach;
        (intensity, self.range.unwrap_or(UNBOUNDED_RANGE), exponent)
    }
}

impl LightKind {
    /// A strength of 1 lights a white matte surface facing the light to white.
    pub fn directional(color: Color, strength: f32) -> Self {
        Self::Directional {
            color,
            illuminance: full_illuminance() * strength,
        }
    }

    pub fn point(color: Color, strength: f32, falloff: Falloff, radius: f32) -> Self {
        let (intensity, range, falloff_exponent) = falloff.resolve(strength);
        Self::Point {
            color,
            intensity,
            range,
            radius,
            falloff_exponent,
        }
    }

    /// `angle` is from the axis to the edge of the cone; `softness` fades that much of it.
    pub fn spot(
        color: Color,
        strength: f32,
        falloff: Falloff,
        radius: f32,
        angle: f32,
        softness: f32,
    ) -> Self {
        let (intensity, range, falloff_exponent) = falloff.resolve(strength);
        // Bevy's cone stops short of a half sphere
        let outer_angle = angle.clamp(0.0, FRAC_PI_2 - 1.0e-3);
        Self::Spot {
            color,
            intensity,
            range,
            radius,
            falloff_exponent,
            inner_angle: outer_angle * (1.0 - softness.clamp(0.0, 1.0)),
            outer_angle,
        }
    }
}

/// The Bevy ambient light for a color and strength.
pub fn ambient(color: LinearRgba, strength: f32) -> AmbientLight {
    AmbientLight {
        color: Color::LinearRgba(color),
        brightness: full_ambient() * strength,
        ..default()
    }
}

/// Places a light's `Transform` with `matrix`.
pub fn place(matrix: Affine3A, transform: &Transform) -> Transform {
    let position = matrix.transform_point3(transform.translation);
    let forward = matrix.transform_vector3(*transform.forward());
    let up = matrix.transform_vector3(*transform.up());
    Transform::from_translation(position).looking_to(forward, up)
}

/// Spawns the Bevy light for a light, lasting the rest of the graphics' draw.
pub(crate) fn spawn_bevy_light(
    commands: &mut Commands,
    graphics: Entity,
    layers: &RenderLayers,
    kind: LightKind,
    transform: Transform,
) {
    let mut entity = commands.spawn((DrawTransient(graphics), transform, layers.clone()));
    match kind {
        LightKind::Directional { color, illuminance } => {
            entity.insert(DirectionalLight {
                color,
                illuminance,
                ..default()
            });
        }
        LightKind::Point {
            color,
            intensity,
            range,
            radius,
            falloff_exponent,
        } => {
            entity.insert(PointLight {
                color,
                intensity,
                range,
                radius,
                falloff_exponent,
                ..default()
            });
        }
        LightKind::Spot {
            color,
            intensity,
            range,
            radius,
            falloff_exponent,
            inner_angle,
            outer_angle,
        } => {
            entity.insert(SpotLight {
                color,
                intensity,
                range,
                radius,
                falloff_exponent,
                inner_angle,
                outer_angle,
                ..default()
            });
        }
    }
}

pub fn create(
    In((graphics, kind, transform)): In<(Entity, LightKind, Transform)>,
    mut commands: Commands,
    graphics_query: Query<(), With<RenderState>>,
) -> Result<Entity, ProcessingError> {
    if !graphics_query.contains(graphics) {
        return Err(ProcessingError::GraphicsNotFound);
    }
    Ok(commands
        .spawn((ProcessingLight(kind), transform, LightOf(graphics)))
        .id())
}

pub fn check_belongs_to(
    In((light, graphics)): In<(Entity, Entity)>,
    lights: Query<&LightOf, With<ProcessingLight>>,
) -> Result<(), ProcessingError> {
    let owner = lights
        .get(light)
        .map_err(|_| ProcessingError::LightNotFound)?;
    if owner.0 != graphics {
        return Err(ProcessingError::LightOnOtherGraphics);
    }
    Ok(())
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    lights: Query<&LightOf, With<ProcessingLight>>,
) -> Result<(), ProcessingError> {
    lights
        .get(entity)
        .map_err(|_| ProcessingError::LightNotFound)?;
    commands.entity(entity).despawn();
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use bevy::ecs::{relationship::RelationshipTarget, system::RunSystemOnce};

    use super::*;
    use crate::{graphics::begin_frame, render::DrawTransients};

    const DIRECTIONAL: LightKind = LightKind::Directional {
        color: Color::WHITE,
        illuminance: 1000.0,
    };

    const POINT: LightKind = LightKind::Point {
        color: Color::WHITE,
        intensity: 1000.0,
        range: 10.0,
        radius: 0.0,
        falloff_exponent: 2.0,
    };

    fn create_light(world: &mut World, graphics: Entity, kind: LightKind) -> Entity {
        let light = world
            .run_system_once_with(create, (graphics, kind, Transform::default()))
            .unwrap()
            .unwrap();
        world.flush();
        light
    }

    fn spawn_lights(world: &mut World, graphics: Entity, kinds: Vec<LightKind>) -> Vec<Entity> {
        world
            .run_system_once(move |mut commands: Commands| {
                for &kind in &kinds {
                    let layers = RenderLayers::layer(1);
                    spawn_bevy_light(&mut commands, graphics, &layers, kind, Transform::default());
                }
            })
            .unwrap();
        world
            .get::<DrawTransients>(graphics)
            .map(|t| t.iter().collect())
            .unwrap_or_default()
    }

    /// Illuminance a Bevy point light gives a facing surface at `distance`.
    fn point_illuminance(kind: LightKind, distance: f32) -> f32 {
        let LightKind::Point {
            intensity,
            falloff_exponent,
            ..
        } = kind
        else {
            panic!("not a point light");
        };
        intensity / (4.0 * PI * distance.powf(falloff_exponent))
    }

    #[test]
    fn full_strength_lights_white_to_white() {
        // a matte surface reflects illuminance / pi, which exposure then scales
        let exposure = Exposure::default().exposure();
        let LightKind::Directional { illuminance, .. } = LightKind::directional(Color::WHITE, 1.0)
        else {
            panic!("not a directional light");
        };
        assert!((illuminance / PI * exposure - 1.0).abs() < 1.0e-5);

        let half = LightKind::directional(Color::WHITE, 0.5);
        let LightKind::Directional { illuminance, .. } = half else {
            panic!("not a directional light");
        };
        assert!((illuminance / full_illuminance() - 0.5).abs() < 1.0e-5);
    }

    #[test]
    fn a_light_without_reach_does_not_dim() {
        let light = LightKind::point(Color::WHITE, 0.5, Falloff::default(), 0.0);
        for distance in [1.0, 100.0, 5000.0] {
            let strength = point_illuminance(light, distance) / full_illuminance();
            assert!((strength - 0.5).abs() < 1.0e-4);
        }
        let LightKind::Point { range, .. } = light else {
            panic!("not a point light");
        };
        assert_eq!(range, UNBOUNDED_RANGE);
    }

    #[test]
    fn reach_is_where_a_light_has_its_strength() {
        let falloff = Falloff {
            reach: Some(300.0),
            ..default()
        };
        let light = LightKind::point(Color::WHITE, 1.0, falloff, 0.0);
        let at = |distance| point_illuminance(light, distance) / full_illuminance();
        assert!((at(300.0) - 1.0).abs() < 1.0e-4);
        assert!((at(600.0) - 0.25).abs() < 1.0e-4);

        let linear = Falloff {
            reach: Some(300.0),
            exponent: 1.0,
            range: Some(900.0),
        };
        let light = LightKind::point(Color::WHITE, 1.0, linear, 0.0);
        let at = |distance| point_illuminance(light, distance) / full_illuminance();
        assert!((at(300.0) - 1.0).abs() < 1.0e-4);
        assert!((at(600.0) - 0.5).abs() < 1.0e-4);
        let LightKind::Point { range, .. } = light else {
            panic!("not a point light");
        };
        assert_eq!(range, 900.0);
    }

    #[test]
    fn spot_softness_fades_the_edge_of_the_cone() {
        let spot = |angle, softness| {
            let kind = LightKind::spot(Color::WHITE, 1.0, Falloff::default(), 0.0, angle, softness);
            let LightKind::Spot {
                inner_angle,
                outer_angle,
                ..
            } = kind
            else {
                panic!("not a spot light");
            };
            (inner_angle, outer_angle)
        };
        assert_eq!(spot(0.5, 0.0), (0.5, 0.5));
        assert_eq!(spot(0.5, 1.0), (0.0, 0.5));
        let (inner, outer) = spot(0.4, 0.25);
        assert!((inner - 0.3).abs() < 1.0e-6 && outer == 0.4);
        // Bevy's cone stops short of a half sphere
        assert!(spot(PI, 0.0).1 < FRAC_PI_2);
    }

    #[test]
    fn full_ambient_lights_white_to_white() {
        let light = ambient(LinearRgba::WHITE, 1.0);
        let lit = light.brightness * 0.4523 * Exposure::default().exposure();
        assert!((lit - 1.0).abs() < 1.0e-5);
        assert_eq!(ambient(LinearRgba::WHITE, 0.0).brightness, 0.0);
    }

    #[test]
    fn a_light_makes_the_draws_after_it_lit() {
        use crate::render::material::MaterialKey;

        let mut state = RenderState::new();
        assert!(matches!(state.material_key(), MaterialKey::Color { .. }));
        state.lit = true;
        assert!(matches!(state.material_key(), MaterialKey::Pbr { .. }));
        // the style itself is untouched, so the next frame starts unlit
        state.begin_frame();
        assert!(matches!(state.material_key(), MaterialKey::Color { .. }));
    }

    #[test]
    fn each_light_spawns_a_bevy_light() {
        let mut world = World::new();
        let graphics = world.spawn_empty().id();
        let spawned = spawn_lights(&mut world, graphics, vec![DIRECTIONAL, POINT]);
        assert_eq!(spawned.len(), 2);
        assert!(world.get::<DirectionalLight>(spawned[0]).is_some());
        assert!(world.get::<PointLight>(spawned[1]).is_some());
    }

    #[test]
    fn the_next_draw_clears_spawned_lights() {
        let mut world = World::new();
        let graphics = world.spawn(RenderState::new()).id();
        let spawned = spawn_lights(&mut world, graphics, vec![DIRECTIONAL]);
        world
            .run_system_once_with(begin_frame, graphics)
            .unwrap()
            .unwrap();
        assert!(world.get_entity(spawned[0]).is_err());
    }

    #[test]
    fn a_created_light_is_not_a_bevy_light() {
        let mut world = World::new();
        let graphics = world.spawn(RenderState::new()).id();
        let light = create_light(&mut world, graphics, DIRECTIONAL);
        assert!(world.get::<DirectionalLight>(light).is_none());
    }

    #[test]
    fn lights_are_despawned_with_their_graphics() {
        let mut world = World::new();
        let graphics = world.spawn(RenderState::new()).id();
        let light = create_light(&mut world, graphics, DIRECTIONAL);
        let transform = Transform::from_xyz(1.0, 2.0, 3.0);
        let immediate = world
            .run_system_once_with(create, (graphics, POINT, transform))
            .unwrap()
            .unwrap();
        world.flush();
        assert_eq!(*world.get::<Transform>(immediate).unwrap(), transform);
        world.despawn(graphics);
        assert!(world.get_entity(light).is_err());
        assert!(world.get_entity(immediate).is_err());
    }

    #[test]
    fn a_light_needs_a_graphics() {
        let mut world = World::new();
        let other = world.spawn_empty().id();
        let created = world
            .run_system_once_with(create, (other, POINT, Transform::default()))
            .unwrap();
        assert!(matches!(created, Err(ProcessingError::GraphicsNotFound)));
        let immediate = world
            .run_system_once_with(create, (other, POINT, Transform::default()))
            .unwrap();
        assert!(matches!(immediate, Err(ProcessingError::GraphicsNotFound)));
    }

    #[test]
    fn a_light_only_belongs_to_the_graphics_that_made_it() {
        let mut world = World::new();
        let graphics = world.spawn(RenderState::new()).id();
        let other_graphics = world.spawn(RenderState::new()).id();
        let light = create_light(&mut world, graphics, DIRECTIONAL);
        let own = world
            .run_system_once_with(check_belongs_to, (light, graphics))
            .unwrap();
        assert!(own.is_ok());
        let other = world
            .run_system_once_with(check_belongs_to, (light, other_graphics))
            .unwrap();
        assert!(matches!(other, Err(ProcessingError::LightOnOtherGraphics)));
        let not_a_light = world
            .run_system_once_with(check_belongs_to, (other_graphics, graphics))
            .unwrap();
        assert!(matches!(not_a_light, Err(ProcessingError::LightNotFound)));
    }

    #[test]
    fn destroy_despawns_a_light() {
        let mut world = World::new();
        let graphics = world.spawn(RenderState::new()).id();
        let light = create_light(&mut world, graphics, DIRECTIONAL);
        let result = world.run_system_once_with(destroy, light).unwrap();
        assert!(result.is_ok());
        world.flush();
        assert!(world.get_entity(light).is_err());
    }

    #[test]
    fn destroy_rejects_an_entity_that_is_not_a_light() {
        let mut world = World::new();
        let other = world.spawn_empty().id();
        let result = world.run_system_once_with(destroy, other).unwrap();
        assert!(matches!(result, Err(ProcessingError::LightNotFound)));
        assert!(world.get_entity(other).is_ok());
    }

    #[test]
    fn identity_keeps_the_placement() {
        let transform = Transform::from_xyz(0.0, 0.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y);
        let placed = place(Affine3A::IDENTITY, &transform);
        assert!(placed.translation.abs_diff_eq(transform.translation, 1e-5));
        assert!(placed.rotation.abs_diff_eq(transform.rotation, 1e-5));
    }

    #[test]
    fn current_matrix_moves_the_light() {
        let matrix = Affine3A::from_translation(Vec3::new(10.0, 0.0, 0.0));
        let placed = place(matrix, &Transform::from_xyz(0.0, 5.0, 0.0));
        assert_eq!(placed.translation, Vec3::new(10.0, 5.0, 0.0));
    }

    #[test]
    fn current_matrix_rotates_the_light_without_scaling_it() {
        let matrix = Affine3A::from_scale(Vec3::splat(2.0)) * Affine3A::from_rotation_y(FRAC_PI_2);
        let placed = place(matrix, &Transform::default());
        assert!(placed.scale.abs_diff_eq(Vec3::ONE, 1e-5));
        assert!(placed.forward().dot(Vec3::NEG_X) > 0.999);
    }
}
