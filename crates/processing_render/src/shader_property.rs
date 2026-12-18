use std::collections::{HashMap, HashSet};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::reflect::PartialReflect;
use bevy::render::storage::ShaderBuffer;
use bevy_naga_reflect::dynamic_shader::DynamicShader;
use bevy_naga_reflect::reflect::ParameterCategory;

use crate::access::{Bound, ShaderBindings};
use crate::compute::{Buffer, Compute, ElementLayout, FlatView, MeshBindingRef};
use crate::geometry::{Attribute, Geometry};
use crate::image::Image as PImage;
use crate::material::custom::{
    FieldPath, checked_value, field_at, field_path, shader_value_to_reflect,
};
use crate::particles::grid::Grid;
use crate::render::filter::Filter;
use crate::shader_value::ShaderValue;
use processing_core::error::{ProcessingError, Result as ProcessingResult};

/// What owns the shader being set, which decides what it can bind.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Compute,
    Filter,
    Material,
}

enum Resource {
    Buffer(Handle<ShaderBuffer>),
    Image(Handle<bevy::image::Image>),
    Mesh(MeshBindingRef),
}

#[derive(SystemParam)]
pub struct Bindable<'w, 's> {
    buffers: Query<'w, 's, &'static Buffer>,
    images: Query<'w, 's, &'static PImage>,
    grids: Query<'w, 's, &'static Grid>,
    geometries: Query<'w, 's, &'static Geometry>,
    attributes: Query<'w, 's, &'static Attribute>,
    meshes: Res<'w, Assets<Mesh>>,
}

impl Bindable<'_, '_> {
    fn mesh(&self, geometry: Entity) -> ProcessingResult<&Mesh> {
        let geometry = self
            .geometries
            .get(geometry)
            .map_err(|_| ProcessingError::GeometryNotFound)?;
        self.meshes
            .get(&geometry.handle)
            .ok_or(ProcessingError::GeometryNotFound)
    }
}

/// A resource bound to a parameter, with the entity it came from.
struct Binding {
    name: String,
    resource: Resource,
    bound: Bound,
}

/// A checked change to what a shader binds, applied whole or not at all.
pub(crate) struct Assignment {
    bindings: Vec<Binding>,
    fields: Vec<(FieldPath, Box<dyn PartialReflect>)>,
    /// Scalar arrays may view a typed buffer of wider elements.
    flat: bool,
}

impl Assignment {
    pub(crate) fn resolve(
        shader: &mut DynamicShader,
        target: Target,
        name: &str,
        value: &ShaderValue,
        bindable: &Bindable,
        flat: bool,
    ) -> ProcessingResult<Self> {
        let mut assignment = Self {
            bindings: Vec::new(),
            fields: Vec::new(),
            flat,
        };
        match value {
            ShaderValue::Buffer(entity) => {
                assignment.buffer(shader, name, *entity, bindable)?;
            }
            ShaderValue::Texture(entity) => {
                if target == Target::Material {
                    return Err(unsupported(name, "a texture"));
                }
                let category = category(shader, name)?;
                if !matches!(
                    category,
                    ParameterCategory::Texture
                        | ParameterCategory::StorageTexture { .. }
                        | ParameterCategory::Sampler
                ) {
                    return Err(ProcessingError::InvalidArgument(format!(
                        "property `{name}` expects {category:?}, got Texture",
                    )));
                }
                let image = bindable
                    .images
                    .get(*entity)
                    .map_err(|_| ProcessingError::ImageNotFound)?;
                let writes = matches!(
                    category,
                    ParameterCategory::StorageTexture { read_only: false }
                );
                assignment.bind(name, Resource::Image(image.handle.clone()), *entity, writes);
            }
            ShaderValue::MeshAttribute(geom, attribute) => {
                if target != Target::Compute {
                    return Err(unsupported(name, "a mesh attribute"));
                }
                require_read_only_storage(shader, name, "mesh attribute")?;
                let attribute_data = bindable
                    .attributes
                    .get(*attribute)
                    .map_err(|_| ProcessingError::InvalidEntity)?;
                if !bindable
                    .mesh(*geom)?
                    .contains_attribute(attribute_data.inner.id)
                {
                    return Err(ProcessingError::InvalidArgument(format!(
                        "the geometry bound to `{name}` has no `{}` attribute",
                        attribute_data.name
                    )));
                }
                assignment.mesh(
                    name,
                    MeshBindingRef::Attribute {
                        geom: *geom,
                        attribute: *attribute,
                    },
                    *geom,
                );
            }
            ShaderValue::MeshIndex(geom) => {
                if target != Target::Compute {
                    return Err(unsupported(name, "a mesh index"));
                }
                require_read_only_storage(shader, name, "mesh index")?;
                if bindable.mesh(*geom)?.indices().is_none() {
                    return Err(ProcessingError::InvalidArgument(format!(
                        "the geometry bound to `{name}` has no indices"
                    )));
                }
                assignment.mesh(name, MeshBindingRef::Index { geom: *geom }, *geom);
            }
            ShaderValue::Grid(entity) => {
                if target == Target::Material {
                    return Err(unsupported(name, "a grid"));
                }
                let grid = bindable
                    .grids
                    .get(*entity)
                    .map_err(|_| ProcessingError::GridNotFound)?;
                assignment.buffer(shader, &format!("{name}_offsets"), grid.offsets, bindable)?;
                assignment.buffer(shader, &format!("{name}_sorted"), grid.sorted, bindable)?;
                for (field, value) in [
                    ("origin", ShaderValue::Float3(grid.params.min)),
                    ("cell_size", ShaderValue::Float(grid.params.cell_size)),
                    ("dims", ShaderValue::UInt3(grid.params.dims)),
                ] {
                    let path = field_path(shader, &format!("{name}.{field}")).map_err(|_| {
                        ProcessingError::InvalidArgument(format!(
                            "`{name}` must be a `particles::Grid` uniform"
                        ))
                    })?;
                    assignment.field(shader, path, &value)?;
                }
            }
            value => {
                let path = field_path(shader, name)?;
                assignment.field(shader, path, value)?;
            }
        }
        Ok(assignment)
    }

    fn field(
        &mut self,
        shader: &mut DynamicShader,
        path: FieldPath,
        value: &ShaderValue,
    ) -> ProcessingResult<()> {
        let category = category(shader, path.param())?;
        if category != ParameterCategory::Uniform {
            return Err(ProcessingError::InvalidArgument(format!(
                "property `{}` expects {category:?}, got a value",
                path.param()
            )));
        }
        let value = checked_value(shader, &path, &*shader_value_to_reflect(value)?)?;
        self.fields.push((path, value));
        Ok(())
    }

    fn bind(&mut self, name: &str, resource: Resource, entity: Entity, writes: bool) {
        self.bindings.push(Binding {
            name: name.to_string(),
            resource,
            bound: Bound { entity, writes },
        });
    }

    fn mesh(&mut self, name: &str, mesh: MeshBindingRef, geometry: Entity) {
        self.bind(name, Resource::Mesh(mesh), geometry, false);
    }

    fn buffer(
        &mut self,
        shader: &DynamicShader,
        name: &str,
        entity: Entity,
        bindable: &Bindable,
    ) -> ProcessingResult<()> {
        let category = category(shader, name)?;
        if !matches!(category, ParameterCategory::Storage { .. }) {
            return Err(ProcessingError::InvalidArgument(format!(
                "property `{name}` expects {category:?}, got Buffer",
            )));
        }
        let buffer = bindable
            .buffers
            .get(entity)
            .map_err(|_| ProcessingError::BufferNotFound)?;
        check_elements(shader, name, buffer.layout, self.flat)?;
        let writes = matches!(category, ParameterCategory::Storage { read_only: false });
        self.bind(
            name,
            Resource::Buffer(buffer.handle.clone()),
            entity,
            writes,
        );
        Ok(())
    }

    /// Each name ends up bound to exactly what this assignment gives it.
    fn commit(
        self,
        shader: &mut DynamicShader,
        mut meshes: Option<&mut HashMap<String, MeshBindingRef>>,
        mut columns: Option<&mut HashSet<String>>,
        tracked: &mut ShaderBindings,
    ) {
        for Binding {
            name,
            resource,
            bound,
        } in self.bindings
        {
            tracked.bind(name.clone(), Some(bound));
            if let Some(meshes) = meshes.as_deref_mut() {
                meshes.remove(&name);
            }
            if let Some(columns) = columns.as_deref_mut() {
                columns.remove(&name);
            }
            shader.unbind(&name);
            match resource {
                Resource::Buffer(handle) => shader.insert(&name, handle),
                Resource::Image(handle) => shader.insert(&name, handle),
                Resource::Mesh(mesh) => {
                    if let Some(meshes) = meshes.as_deref_mut() {
                        meshes.insert(name, mesh);
                    }
                }
            }
        }
        for (path, value) in self.fields {
            if let Some(field) = field_at(shader, &path) {
                field.apply(&*value);
            }
        }
    }

    pub(crate) fn commit_to_compute(self, compute: &mut Compute, tracked: &mut ShaderBindings) {
        let Compute {
            shader,
            mesh_bindings,
            column_bindings,
            ..
        } = compute;
        self.commit(shader, Some(mesh_bindings), Some(column_bindings), tracked)
    }

    pub(crate) fn commit_to_shader(self, shader: &mut DynamicShader, tracked: &mut ShaderBindings) {
        self.commit(shader, None, None, tracked)
    }
}

fn category(shader: &DynamicShader, name: &str) -> ProcessingResult<ParameterCategory> {
    shader
        .reflection()
        .parameter(name)
        .map(|p| p.category())
        .ok_or_else(|| ProcessingError::UnknownShaderProperty(name.to_string()))
}

/// A storage array's element stride, and its component count if it's a scalar or vector.
fn storage_element(shader: &DynamicShader, name: &str) -> Option<(Option<u32>, u32)> {
    let reflection = shader.reflection();
    let parameter = reflection.parameter(name)?;
    let ty = parameter.ty();
    let &naga::TypeInner::Array { base, stride, .. } = ty.inner() else {
        return None;
    };
    let components = match reflection.module().types[base].inner {
        naga::TypeInner::Scalar(_) | naga::TypeInner::Atomic(_) => Some(1),
        naga::TypeInner::Vector { size, .. } => Some(size as u32),
        _ => None,
    };
    Some((components, stride))
}

fn wgsl_element(components: u32) -> String {
    match components {
        1 => "f32".to_string(),
        n => format!("vec{n}<f32>"),
    }
}

/// Whether the array `name` reads a typed buffer's elements where they are stored.
fn check_elements(
    shader: &DynamicShader,
    name: &str,
    layout: Option<ElementLayout>,
    flat: bool,
) -> ProcessingResult<()> {
    let Some(layout) = layout else {
        return Ok(());
    };
    let Some((components, stride)) = storage_element(shader, name) else {
        return Ok(());
    };
    let held = layout.components();
    match components {
        Some(declared) if declared == held => Ok(()),
        Some(1) if flat => Ok(()),
        Some(declared) if held <= 4 => Err(ProcessingError::InvalidArgument(format!(
            "`{name}` is declared `array<{}>`, but the buffer holds `{}` elements. \
             Declare it `array<{}>`",
            wgsl_element(declared),
            wgsl_element(held),
            wgsl_element(held),
        ))),
        None if stride == layout.stride => Ok(()),
        _ => Err(ProcessingError::InvalidArgument(format!(
            "the elements of `{name}` take {stride} bytes each, but the buffer's take {}",
            layout.stride
        ))),
    }
}

fn unsupported(name: &str, kind: &str) -> ProcessingError {
    ProcessingError::InvalidArgument(format!("property `{name}` can't be bound to {kind} here"))
}

fn require_read_only_storage(
    shader: &DynamicShader,
    name: &str,
    kind: &str,
) -> ProcessingResult<()> {
    let category = category(shader, name)?;
    let ParameterCategory::Storage { read_only } = category else {
        return Err(ProcessingError::InvalidArgument(format!(
            "property `{name}` expects {category:?}, got {kind}",
        )));
    };
    if !read_only {
        return Err(ProcessingError::InvalidArgument(format!(
            "property `{name}` is read-write; {kind} buffers can only bind as read-only",
        )));
    }
    Ok(())
}

/// Sets a compute or filter parameter, returning whether `entity` is either.
pub fn set_property(
    InRef((entity, name, value)): InRef<(Entity, String, ShaderValue)>,
    mut computes: Query<(&mut Compute, &mut ShaderBindings, Has<FlatView>)>,
    mut filters: Query<(&mut Filter, &mut ShaderBindings), Without<Compute>>,
    bindable: Bindable,
) -> ProcessingResult<bool> {
    if let Ok((mut compute, mut tracked, flat)) = computes.get_mut(*entity) {
        let assignment = Assignment::resolve(
            &mut compute.bypass_change_detection().shader,
            Target::Compute,
            name,
            value,
            &bindable,
            flat,
        )?;
        assignment.commit_to_compute(&mut compute, &mut tracked);
        return Ok(true);
    }
    if let Ok((mut filter, mut tracked)) = filters.get_mut(*entity) {
        let assignment = Assignment::resolve(
            &mut filter.bypass_change_detection().shader,
            Target::Filter,
            name,
            value,
            &bindable,
            false,
        )?;
        assignment.commit_to_shader(&mut filter.shader, &mut tracked);
        return Ok(true);
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shader(arrays: &str) -> DynamicShader {
        let source = format!(
            "struct Pair {{ a: f32, b: f32, c: f32 }}
            {arrays}
            @compute @workgroup_size(1) fn main() {{ _ = arrayLength(&position); }}"
        );
        DynamicShader::new(naga::front::wgsl::parse_str(&source).unwrap()).unwrap()
    }

    const FLAT: &str = "@group(0) @binding(0) var<storage, read> position: array<f32>;";
    const VEC3: &str = "@group(0) @binding(0) var<storage, read> position: array<vec3<f32>>;";
    const STRUCT: &str = "@group(0) @binding(0) var<storage, read> position: array<Pair>;";

    #[test]
    fn a_vector_column_binds_to_a_vector_array() {
        let layout = Some(ElementLayout::of(3));
        assert!(check_elements(&shader(VEC3), "position", layout, false).is_ok());
    }

    #[test]
    fn a_vector_column_does_not_bind_to_a_scalar_array() {
        let layout = Some(ElementLayout::of(3));
        let error = check_elements(&shader(FLAT), "position", layout, false).unwrap_err();
        assert!(error.to_string().contains("array<vec3<f32>>"), "{error}");
    }

    #[test]
    fn a_flat_kernel_views_a_vector_column() {
        let layout = Some(ElementLayout::of(3));
        assert!(check_elements(&shader(FLAT), "position", layout, true).is_ok());
    }

    #[test]
    fn a_scalar_column_does_not_bind_to_a_vector_array() {
        let layout = Some(ElementLayout::of(1));
        assert!(check_elements(&shader(VEC3), "position", layout, true).is_err());
    }

    #[test]
    fn a_struct_array_needs_the_same_stride() {
        let layout = Some(ElementLayout::of(3));
        assert!(check_elements(&shader(STRUCT), "position", layout, false).is_err());
    }

    #[test]
    fn raw_bytes_bind_to_anything() {
        assert!(check_elements(&shader(VEC3), "position", None, false).is_ok());
        assert!(check_elements(&shader(FLAT), "position", None, false).is_ok());
    }
}
