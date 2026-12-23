pub mod custom;
pub mod pbr;

use crate::render::command::Blend;
use crate::render::material::{MaterialHandle, SOLID, blended_alpha_mode};
use crate::shader_value::ShaderValue;
use bevy::material::descriptor::RenderPipelineDescriptor;
use bevy::material::specialize::SpecializedMeshPipelineError;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{
    ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, BlendState, CompareFunction, Face};
use bevy::shader::ShaderRef;
use processing_core::error::{self, ProcessingError};

/// The mesh vertex stage that reads the per-instance fill.
pub(crate) const PROCESSING_VERTEX_SHADER: Handle<Shader> =
    bevy::asset::uuid_handle!("6f1f3c1e-2b7a-4d0e-9a53-8c2f4be7a901");

/// The fragment stage of a custom material that has none.
pub(crate) const PROCESSING_FRAGMENT_SHADER: Handle<Shader> =
    bevy::asset::uuid_handle!("0b9d7c52-41e6-4f3a-8d27-5a1c9e6f2b04");

pub struct ProcessingMaterialPlugin;

impl Plugin for ProcessingMaterialPlugin {
    fn build(&self, app: &mut App) {
        crate::internal_shader!(app, PROCESSING_VERTEX_SHADER, "vertex.wesl");
        crate::internal_shader!(app, PROCESSING_FRAGMENT_SHADER, "fragment.wesl");
        app.init_resource::<custom::Variants<PbrMaterial>>();
        app.add_plugins(bevy::pbr::MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, ProcessingMaterial>,
        >::default());

        let world = app.world_mut();
        let handle = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                unlit: true,
                cull_mode: None,
                base_color: Color::WHITE,
                ..default()
            });
        let entity = world.spawn(MaterialHandle(handle.untyped())).id();
        world.insert_resource(DefaultMaterial(entity));
    }
}

#[derive(Resource)]
pub struct DefaultMaterial(pub Entity);

/// Copies a material asset before editing.
pub(crate) fn snapshot(world: &mut World, entity: Entity) -> error::Result<()> {
    let untyped = world
        .get::<MaterialHandle>(entity)
        .ok_or(ProcessingError::MaterialNotFound)?
        .0
        .clone();
    let copy = copy_asset::<PbrMaterial>(world, &untyped)
        .or_else(|| copy_asset::<crate::particles::material::ParticlesMaterial>(world, &untyped))
        .or_else(|| copy_asset::<custom::CustomMaterial>(world, &untyped))
        .or_else(|| copy_asset::<StandardMaterial>(world, &untyped))
        .ok_or(ProcessingError::MaterialNotFound)?;
    world.entity_mut(entity).insert(MaterialHandle(copy));
    Ok(())
}

fn copy_asset<A: Asset + Clone>(
    world: &mut World,
    untyped: &UntypedHandle,
) -> Option<UntypedHandle> {
    let handle = untyped.clone().try_typed::<A>().ok()?;
    let copy = world.resource::<Assets<A>>().get(&handle)?.clone();
    Some(world.resource_mut::<Assets<A>>().add(copy).untyped())
}

pub fn create_pbr(
    mut commands: Commands,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, ProcessingMaterial>>>,
) -> Entity {
    let handle = materials.add(ExtendedMaterial {
        base: StandardMaterial {
            unlit: false,
            cull_mode: None,
            ..default()
        },
        extension: ProcessingMaterial {
            inherit_blend: true,
            ..default()
        },
    });
    commands.spawn(MaterialHandle(handle.untyped())).id()
}

pub fn set_property(
    In((entity, name, value)): In<(Entity, String, ShaderValue)>,
    mut material_handles: Query<(&mut MaterialHandle, &mut crate::access::ShaderBindings)>,
    images: Query<&crate::image::Image>,
    mut extended_materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, ProcessingMaterial>>>,
    mut particles_materials: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom_materials: ResMut<Assets<custom::CustomMaterial>>,
    bindable: crate::shader_property::Bindable,
) -> error::Result<()> {
    let texture_handle = match &value {
        ShaderValue::Texture(img_entity) => Some(
            images
                .get(*img_entity)
                .map_err(|_| ProcessingError::ImageNotFound)?
                .handle
                .clone(),
        ),
        _ => None,
    };

    let (mut untyped, mut tracked) = material_handles
        .get_mut(entity)
        .map_err(|_| ProcessingError::MaterialNotFound)?;
    untyped.set_changed();

    if let Ok(handle) = untyped
        .0
        .clone()
        .try_typed::<ExtendedMaterial<StandardMaterial, ProcessingMaterial>>()
    {
        let mut extended = extended_materials
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?;
        return pbr::set_property(&mut extended.base, &name, &value, texture_handle);
    }

    if let Ok(handle) = untyped
        .0
        .clone()
        .try_typed::<crate::particles::material::ParticlesMaterial>()
    {
        let mut extended = particles_materials
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?;
        return pbr::set_property(&mut extended.base, &name, &value, texture_handle);
    }

    if let Ok(handle) = untyped.0.clone().try_typed::<custom::CustomMaterial>() {
        let mut mat = custom_materials
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?;
        let assignment = crate::shader_property::Assignment::resolve(
            &mut mat.bypass_change_detection().shader,
            crate::shader_property::Target::Material,
            &name,
            &value,
            &bindable,
            false,
        )?;
        assignment.commit_to_shader(&mut mat.shader, &mut tracked);
        return Ok(());
    }

    Err(ProcessingError::MaterialNotFound)
}

type PbrMaterial = ExtendedMaterial<StandardMaterial, ProcessingMaterial>;

enum MaterialMut<'a> {
    Pbr(&'a mut PbrMaterial),
    Particles(&'a mut crate::particles::material::ParticlesMaterial),
    Custom(&'a mut custom::CustomMaterial),
}

fn edit_material(
    entity: Entity,
    material_handles: &mut Query<&mut MaterialHandle>,
    pbr: &mut Assets<PbrMaterial>,
    particles: &mut Assets<crate::particles::material::ParticlesMaterial>,
    custom: &mut Assets<custom::CustomMaterial>,
    f: impl FnOnce(MaterialMut) -> error::Result<()>,
) -> error::Result<()> {
    let mut untyped = material_handles
        .get_mut(entity)
        .map_err(|_| ProcessingError::MaterialNotFound)?;
    untyped.set_changed();
    if let Ok(handle) = untyped.0.clone().try_typed::<PbrMaterial>() {
        let mat = pbr
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?
            .into_inner();
        return f(MaterialMut::Pbr(mat));
    }
    if let Ok(handle) = untyped
        .0
        .clone()
        .try_typed::<crate::particles::material::ParticlesMaterial>()
    {
        let mat = particles
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?
            .into_inner();
        return f(MaterialMut::Particles(mat));
    }
    if let Ok(handle) = untyped.0.clone().try_typed::<custom::CustomMaterial>() {
        let mat = custom
            .get_mut(&handle)
            .ok_or(ProcessingError::MaterialNotFound)?
            .into_inner();
        return f(MaterialMut::Custom(mat));
    }
    Err(ProcessingError::MaterialNotFound)
}

fn set_base_double_sided(base: &mut StandardMaterial, value: bool) {
    base.double_sided = value;
    base.cull_mode = if value { None } else { Some(Face::Back) };
}

/// Changes a copy of a built-in material into what a draw needs.
pub(crate) fn apply_pbr_variant(material: &mut PbrMaterial, key: custom::VariantKey) {
    material.extension.instance_fill = key.instance_fill;
    // without a blend mode to follow, the material keeps its own
    if key.blend_state.is_some() {
        material.extension.blend_state = key.blend_state;
        material.base.alpha_mode = blended_alpha_mode(key.blend_state, false);
    }
    let extension = &mut material.extension;
    let sorted = key
        .depth
        .apply(&mut extension.depth_test, &mut extension.depth_write);
    if sorted && material.base.alpha_mode == AlphaMode::Opaque {
        material.base.alpha_mode = AlphaMode::Blend;
        extension.blend_state.get_or_insert(SOLID);
    }
}

/// Discards a material's fragments with alpha below `cutoff`; `None` keeps them all.
pub fn set_mask(
    In((entity, cutoff)): In<(Entity, Option<f32>)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| {
            match m {
                MaterialMut::Pbr(mat) => mat.base.alpha_cutoff = cutoff,
                MaterialMut::Particles(mat) => mat.base.alpha_cutoff = cutoff,
                MaterialMut::Custom(mat) => {
                    mat.mask = cutoff;
                    custom::apply_mask(mat);
                }
            }
            Ok(())
        },
    )
}

pub fn set_double_sided(
    In((entity, value)): In<(Entity, bool)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| {
            match m {
                MaterialMut::Pbr(mat) => set_base_double_sided(&mut mat.base, value),
                MaterialMut::Particles(mat) => set_base_double_sided(&mut mat.base, value),
                MaterialMut::Custom(mat) => mat.double_sided = Some(value),
            }
            Ok(())
        },
    )
}

pub fn set_unlit(
    In((entity, value)): In<(Entity, bool)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| match m {
            MaterialMut::Pbr(mat) => {
                mat.base.unlit = value;
                Ok(())
            }
            MaterialMut::Particles(mat) => {
                mat.base.unlit = value;
                Ok(())
            }
            MaterialMut::Custom(_) => Err(ProcessingError::InvalidArgument(
                "unlit is not applicable to custom-shader materials; the shader defines lighting"
                    .to_string(),
            )),
        },
    )
}

pub fn set_depth_write(
    In((entity, value)): In<(Entity, bool)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| match m {
            MaterialMut::Pbr(mat) => {
                mat.extension.depth_write = Some(value);
                Ok(())
            }
            MaterialMut::Particles(_) => Err(ProcessingError::InvalidArgument(
                "depth-write is not yet configurable on particle materials".to_string(),
            )),
            MaterialMut::Custom(mat) => {
                mat.depth_write = Some(value);
                Ok(())
            }
        },
    )
}

pub fn set_depth_test(
    In((entity, value)): In<(Entity, bool)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| match m {
            MaterialMut::Pbr(mat) => {
                mat.extension.depth_test = Some(value);
                Ok(())
            }
            MaterialMut::Particles(_) => Err(ProcessingError::InvalidArgument(
                "depth-test is not yet configurable on particle materials".to_string(),
            )),
            MaterialMut::Custom(mat) => {
                mat.depth_test = Some(value);
                Ok(())
            }
        },
    )
}

/// How a material combines with what is behind it; `None` follows the current blend mode.
pub fn set_blend_mode(
    In((entity, blend)): In<(Entity, Option<Blend>)>,
    mut material_handles: Query<&mut MaterialHandle>,
    mut pbr: ResMut<Assets<PbrMaterial>>,
    mut particles: ResMut<Assets<crate::particles::material::ParticlesMaterial>>,
    mut custom: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    let blend_state = match blend {
        Some(Blend::Equation(blend_state)) => Some(blend_state),
        Some(Blend::Opaque) | None => None,
    };
    edit_material(
        entity,
        &mut material_handles,
        &mut pbr,
        &mut particles,
        &mut custom,
        |m| match m {
            MaterialMut::Pbr(mat) => {
                mat.extension.inherit_blend = blend.is_none();
                mat.extension.blend_state = blend_state;
                mat.base.alpha_mode = blended_alpha_mode(blend_state, false);
                Ok(())
            }
            MaterialMut::Particles(_) => Err(ProcessingError::InvalidArgument(
                "a blend mode is not yet configurable on particle materials".to_string(),
            )),
            MaterialMut::Custom(mat) => {
                mat.inherit_blend = blend.is_none();
                mat.blend_state = blend_state;
                mat.alpha_mode = blended_alpha_mode(blend_state, false);
                Ok(())
            }
        },
    )
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    material_handles: Query<&MaterialHandle>,
    mut extended_materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, ProcessingMaterial>>>,
    mut custom_materials: ResMut<Assets<custom::CustomMaterial>>,
) -> error::Result<()> {
    let untyped = material_handles
        .get(entity)
        .map_err(|_| ProcessingError::MaterialNotFound)?;
    if let Ok(handle) = untyped
        .0
        .clone()
        .try_typed::<ExtendedMaterial<StandardMaterial, ProcessingMaterial>>()
    {
        extended_materials.remove(&handle);
    }
    if let Ok(handle) = untyped.0.clone().try_typed::<custom::CustomMaterial>() {
        custom_materials.remove(&handle);
    }
    commands.entity(entity).despawn();
    Ok(())
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
#[bind_group_data(ProcessingMaterialKey)]
pub struct ProcessingMaterial {
    pub blend_state: Option<BlendState>,
    /// no blend mode of its own, so it follows the current one when drawn
    pub inherit_blend: bool,
    pub depth_write: Option<bool>,
    pub depth_test: Option<bool>,
    /// the fill is the sRGB8 RGBA color packed in each instance's `MeshTag`
    pub instance_fill: bool,
}

#[repr(C)]
#[derive(Eq, PartialEq, Hash, Copy, Clone)]
pub struct ProcessingMaterialKey {
    blend_state: Option<BlendState>,
    depth_write: Option<bool>,
    depth_test: Option<bool>,
    instance_fill: bool,
}

impl From<&ProcessingMaterial> for ProcessingMaterialKey {
    fn from(mat: &ProcessingMaterial) -> Self {
        ProcessingMaterialKey {
            blend_state: mat.blend_state,
            depth_write: mat.depth_write,
            depth_test: mat.depth_test,
            instance_fill: mat.instance_fill,
        }
    }
}

impl MaterialExtension for ProcessingMaterial {
    fn vertex_shader() -> ShaderRef {
        PROCESSING_VERTEX_SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        <StandardMaterial as Material>::fragment_shader()
    }

    fn specialize(
        _pipeline: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> std::result::Result<(), SpecializedMeshPipelineError> {
        apply_pipeline_state(
            descriptor,
            key.bind_group_data.blend_state,
            key.bind_group_data.depth_write,
            key.bind_group_data.depth_test,
        );
        // the prepass has a vertex stage of its own
        if key.bind_group_data.instance_fill && uses_processing_vertex(descriptor) {
            descriptor.vertex.shader_defs.push("INSTANCE_FILL".into());
            if !layout.0.contains(Mesh::ATTRIBUTE_COLOR) {
                output_missing_colors(descriptor);
            }
        }
        Ok(())
    }
}

pub(crate) fn uses_processing_vertex(descriptor: &RenderPipelineDescriptor) -> bool {
    descriptor.vertex.shader == PROCESSING_VERTEX_SHADER
}

/// Has the vertex stage output a white color for a mesh that has none.
pub(crate) fn output_missing_colors(descriptor: &mut RenderPipelineDescriptor) {
    descriptor
        .vertex
        .shader_defs
        .extend(["VERTEX_COLORS".into(), "MESH_COLORS_MISSING".into()]);
    if let Some(fragment) = &mut descriptor.fragment {
        fragment.shader_defs.push("VERTEX_COLORS".into());
    }
}

/// Has the vertex stage output a zero uv for a mesh that has none.
pub(crate) fn output_missing_uvs(descriptor: &mut RenderPipelineDescriptor) {
    descriptor.vertex.shader_defs.extend([
        "VERTEX_UVS".into(),
        "VERTEX_UVS_A".into(),
        "MESH_UVS_MISSING".into(),
    ]);
    if let Some(fragment) = &mut descriptor.fragment {
        fragment
            .shader_defs
            .extend(["VERTEX_UVS".into(), "VERTEX_UVS_A".into()]);
    }
}

/// The projection's y flip (`graphics::Y_FLIP`) mirrors triangle winding, so clockwise is the
/// front face; keeps `cull_mode` and `double_sided` lighting correct. A shadow pass rendered
/// from a light's view would need the default winding instead.
pub(crate) fn apply_processing_winding(descriptor: &mut RenderPipelineDescriptor) {
    descriptor.primitive.front_face = bevy::render::render_resource::FrontFace::Cw;
}

pub(crate) fn apply_pipeline_state(
    descriptor: &mut RenderPipelineDescriptor,
    blend_state: Option<BlendState>,
    depth_write: Option<bool>,
    depth_test: Option<bool>,
) {
    apply_processing_winding(descriptor);
    if let Some(blend_state) = blend_state
        && let Some(fragment_state) = &mut descriptor.fragment
    {
        for target in fragment_state.targets.iter_mut().flatten() {
            target.blend = Some(blend_state);
        }
    }
    let Some(depth_stencil) = &mut descriptor.depth_stencil else {
        return;
    };
    if let Some(depth_write) = depth_write {
        depth_stencil.depth_write_enabled = Some(depth_write);
    }
    if depth_test == Some(false) {
        depth_stencil.depth_compare = Some(CompareFunction::Always);
        // like OpenGL, nothing is written without the test unless asked for
        depth_stencil.depth_write_enabled = Some(depth_write == Some(true));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::material::Depth;
    use custom::VariantKey;

    fn material(blend_state: Option<BlendState>) -> PbrMaterial {
        let mut material = PbrMaterial::default();
        material.extension.blend_state = blend_state;
        material.base.alpha_mode = blended_alpha_mode(blend_state, false);
        material.base.alpha_cutoff = Some(0.5);
        material
    }

    #[test]
    fn an_edit_marks_the_material_changed() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Assets<PbrMaterial>>();
        world.init_resource::<Assets<crate::particles::material::ParticlesMaterial>>();
        world.init_resource::<Assets<custom::CustomMaterial>>();
        let entity = world.run_system_once(create_pbr).unwrap();
        let edited = |world: &World| {
            world
                .entity(entity)
                .get_ref::<MaterialHandle>()
                .unwrap()
                .last_changed()
        };
        let created = edited(&world);
        // a flush between them, as far as ticks go
        world.increment_change_tick();

        world
            .run_system_once_with(set_double_sided, (entity, true))
            .unwrap()
            .unwrap();
        assert_ne!(edited(&world), created);
    }

    #[test]
    fn a_fill_only_variant_keeps_the_materials_own_blending() {
        let mut variant = material(Some(BlendState::ALPHA_BLENDING));
        let key = VariantKey {
            blend_state: None,
            instance_fill: true,
            depth: Depth::DEFAULT,
        };
        apply_pbr_variant(&mut variant, key);
        assert!(variant.extension.instance_fill);
        assert_eq!(
            variant.extension.blend_state,
            Some(BlendState::ALPHA_BLENDING)
        );
        assert_eq!(variant.base.alpha_mode, AlphaMode::Blend);
        assert_eq!(variant.base.alpha_cutoff, Some(0.5));
    }

    #[test]
    fn a_variant_follows_the_blend_mode_it_is_drawn_with() {
        let mut variant = material(None);
        let key = VariantKey {
            blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            instance_fill: false,
            depth: Depth::DEFAULT,
        };
        apply_pbr_variant(&mut variant, key);
        assert_eq!(variant.extension.blend_state, key.blend_state);
        assert_eq!(variant.base.alpha_mode, AlphaMode::Premultiplied);
        assert_eq!(variant.base.alpha_cutoff, Some(0.5));
    }

    fn drawn_with(depth: Depth) -> VariantKey {
        VariantKey {
            blend_state: None,
            instance_fill: false,
            depth,
        }
    }

    #[test]
    fn a_solid_material_drawn_without_the_depth_test_is_sorted() {
        let mut variant = material(None);
        let depth = Depth {
            test: false,
            write: true,
        };
        apply_pbr_variant(&mut variant, drawn_with(depth));
        assert_eq!(variant.extension.depth_test, Some(false));
        assert_eq!(variant.extension.depth_write, None);
        assert_eq!(variant.base.alpha_mode, AlphaMode::Blend);
        assert_eq!(variant.extension.blend_state, Some(SOLID));
    }

    #[test]
    fn a_materials_own_depth_settings_win_over_the_draws() {
        let mut variant = material(Some(BlendState::ALPHA_BLENDING));
        variant.extension.depth_write = Some(true);
        variant.extension.depth_test = Some(true);
        let depth = Depth {
            test: false,
            write: false,
        };
        apply_pbr_variant(&mut variant, drawn_with(depth));
        assert_eq!(variant.extension.depth_write, Some(true));
        assert_eq!(variant.extension.depth_test, Some(true));
        assert_eq!(
            variant.extension.blend_state,
            Some(BlendState::ALPHA_BLENDING)
        );
    }

    fn depth_state(depth_write: Option<bool>, depth_test: Option<bool>) -> (bool, CompareFunction) {
        use bevy::render::render_resource::{DepthStencilState, TextureFormat};
        let mut descriptor = RenderPipelineDescriptor {
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::GreaterEqual),
                stencil: default(),
                bias: default(),
            }),
            ..default()
        };
        apply_pipeline_state(&mut descriptor, None, depth_write, depth_test);
        let depth_stencil = descriptor.depth_stencil.unwrap();
        (
            depth_stencil.depth_write_enabled.unwrap(),
            depth_stencil.depth_compare.unwrap(),
        )
    }

    #[test]
    fn a_pipeline_without_the_depth_test_writes_depth_only_when_asked() {
        let tested = CompareFunction::GreaterEqual;
        assert_eq!(depth_state(None, None), (true, tested));
        assert_eq!(depth_state(Some(false), None), (false, tested));
        assert_eq!(
            depth_state(None, Some(false)),
            (false, CompareFunction::Always)
        );
        assert_eq!(
            depth_state(Some(true), Some(false)),
            (true, CompareFunction::Always)
        );
    }
}
