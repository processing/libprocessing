use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::prelude::*;

use processing_core::app_mut;
use processing_core::error::{self, ProcessingError, Result};

use crate::geometry::Geometry;
use crate::particles::kernels::{extract_geometry_aabb, set_requires};
use crate::shader_value::ShaderValue;
use crate::{
    buffer_create_with_data, compute_create, compute_destroy, compute_keep_defaults, compute_set,
    geometry_attribute_position, shader_load,
};

/// Where a scatter kernel places particles on its source geometry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScatterKind {
    Surface,
    Volume,
}

/// Write counts a value was computed from, and the value.
type Prepared<T> = Option<(Vec<(Entity, u64)>, T)>;

/// What particle kernels have computed from a geometry's vertices.
#[derive(Component, Default)]
struct ParticleSource {
    surface: Prepared<Entity>,
    volume: Prepared<Entity>,
    bounds: Prepared<([f32; 3], [f32; 3])>,
}

fn with_source<T>(geometry: Entity, f: impl FnOnce(&mut ParticleSource) -> T) -> error::Result<T> {
    app_mut(|app| {
        let mut entity = app
            .world_mut()
            .get_entity_mut(geometry)
            .map_err(|_| ProcessingError::GeometryNotFound)?;
        if !entity.contains::<Geometry>() {
            return Err(ProcessingError::GeometryNotFound);
        }
        Ok(f(&mut entity
            .entry::<ParticleSource>()
            .or_default()
            .into_mut()))
    })
}

/// The scatter kernel of a geometry, prepared again after the geometry changes and destroyed with it.
pub fn particles_scatter_kernel(geometry: Entity, kind: ScatterKind) -> error::Result<Entity> {
    fn slot(source: &mut ParticleSource, kind: ScatterKind) -> &mut Prepared<Entity> {
        match kind {
            ScatterKind::Surface => &mut source.surface,
            ScatterKind::Volume => &mut source.volume,
        }
    }

    let changes = crate::changes(geometry)?;
    let prepared = with_source(geometry, |source| slot(source, kind).clone())?;
    if let Some((at, kernel)) = &prepared
        && *at == changes
    {
        return Ok(*kernel);
    }

    let kernel = match kind {
        ScatterKind::Surface => particles_scatter_create(geometry)?,
        ScatterKind::Volume => particles_scatter_volume_create(geometry)?,
    };
    compute_keep_defaults(kernel)?;
    own(geometry, &[kernel])?;
    with_source(geometry, |source| {
        *slot(source, kind) = Some((changes, kernel))
    })?;
    if let Some((_, old)) = prepared {
        compute_destroy(old)?;
    }
    Ok(kernel)
}

/// The smallest and largest corners of a geometry's bounding box.
pub fn geometry_bounds(geometry: Entity) -> error::Result<([f32; 3], [f32; 3])> {
    let changes = crate::changes(geometry)?;
    let prepared = with_source(geometry, |source| source.bounds.clone())?;
    if let Some((at, bounds)) = prepared
        && at == changes
    {
        return Ok(bounds);
    }
    let bounds = app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(extract_geometry_aabb, geometry)
            .unwrap()
    })?;
    with_source(geometry, |source| source.bounds = Some((changes, bounds)))?;
    Ok(bounds)
}

fn own(owner: Entity, owned: &[Entity]) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut().entity_mut(owner).add_children(owned);
        Ok(())
    })
}

pub fn particles_scatter_create(source_geometry: Entity) -> error::Result<Entity> {
    let (cdf_bytes, indices_bytes, uv_bytes, face_count) = app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(prepare_scatter_source, source_geometry)
            .unwrap()
    })?;

    let cdf_buf = buffer_create_with_data(cdf_bytes)?;
    let idx_buf = buffer_create_with_data(indices_bytes)?;
    let uv_buf = buffer_create_with_data(uv_bytes)?;

    let shader =
        shader_load("embedded://processing_render/particles/kernels/scatter_surface.wgsl")?;
    let scatter = compute_create(shader)?;
    set_requires(scatter, &["position", "scale", "age", "life", "uv"])?;

    let position_attr = geometry_attribute_position();
    compute_set(
        scatter,
        "source_position",
        ShaderValue::MeshAttribute(source_geometry, position_attr),
    )?;
    compute_set(scatter, "source_indices", ShaderValue::Buffer(idx_buf))?;
    compute_set(scatter, "cdf", ShaderValue::Buffer(cdf_buf))?;
    compute_set(scatter, "source_uv", ShaderValue::Buffer(uv_buf))?;
    compute_set(scatter, "face_count", ShaderValue::UInt(face_count))?;
    compute_set(scatter, "seed", ShaderValue::UInt(0xc0ffeeu32))?;
    own(scatter, &[cdf_buf, idx_buf, uv_buf])?;

    Ok(scatter)
}

pub fn particles_scatter_volume_create(source_geometry: Entity) -> error::Result<Entity> {
    let (indices_bytes, aabb_min, aabb_max, face_count) = app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(prepare_scatter_volume_source, source_geometry)
            .unwrap()
    })?;

    let idx_buf = buffer_create_with_data(indices_bytes)?;

    let shader = shader_load("embedded://processing_render/particles/kernels/scatter_volume.wgsl")?;
    let scatter = compute_create(shader)?;

    let position_attr = geometry_attribute_position();
    compute_set(
        scatter,
        "source_position",
        ShaderValue::MeshAttribute(source_geometry, position_attr),
    )?;
    compute_set(scatter, "source_indices", ShaderValue::Buffer(idx_buf))?;
    compute_set(
        scatter,
        "aabb_min",
        ShaderValue::Float4([aabb_min[0], aabb_min[1], aabb_min[2], 0.0]),
    )?;
    compute_set(
        scatter,
        "aabb_max",
        ShaderValue::Float4([aabb_max[0], aabb_max[1], aabb_max[2], 0.0]),
    )?;
    compute_set(scatter, "face_count", ShaderValue::UInt(face_count))?;
    compute_set(scatter, "max_attempts", ShaderValue::UInt(32))?;
    compute_set(scatter, "seed", ShaderValue::UInt(0xc0ffeeu32))?;
    own(scatter, &[idx_buf])?;

    Ok(scatter)
}

/// Gives each vertex attribute its own GPU buffer, which the kernels bind.
fn separate_attributes(meshes: &mut Assets<Mesh>, handle: &Handle<Mesh>) -> Result<()> {
    let mesh = meshes
        .get(handle)
        .ok_or(ProcessingError::GeometryNotFound)?;
    // `get_mut` uploads the mesh again, which would undo what a kernel wrote to it
    if mesh.binding_count() < mesh.attributes().count() {
        meshes
            .get_mut(handle)
            .ok_or(ProcessingError::GeometryNotFound)?
            .into_inner()
            .deinterleave();
    }
    Ok(())
}

fn extract_scatter_geometry(mesh: &Mesh) -> Result<(Vec<[f32; 3]>, Vec<u32>)> {
    let positions = match mesh.attribute(Mesh::ATTRIBUTE_POSITION) {
        Some(VertexAttributeValues::Float32x3(p)) => p.clone(),
        _ => {
            return Err(ProcessingError::InvalidArgument(
                "scatter source mesh has no Float32x3 position attribute".to_string(),
            ));
        }
    };

    let dense_indices: Vec<u32> = match mesh.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| i as u32).collect(),
        Some(Indices::U32(v)) => v.clone(),
        None => {
            if positions.len() % 3 != 0 {
                return Err(ProcessingError::InvalidArgument(
                    "scatter source mesh has no indices and a vertex count that isn't a \
                     multiple of 3"
                        .to_string(),
                ));
            }
            (0..positions.len() as u32).collect()
        }
    };

    if !dense_indices.len().is_multiple_of(3) {
        return Err(ProcessingError::InvalidArgument(
            "scatter source mesh has a non-triangle index list".to_string(),
        ));
    }
    if dense_indices.is_empty() {
        return Err(ProcessingError::InvalidArgument(
            "scatter source mesh has no triangles".to_string(),
        ));
    }

    Ok((positions, dense_indices))
}

pub fn prepare_scatter_source(
    In(geom_entity): In<Entity>,
    geometries: Query<&Geometry>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<(Vec<u8>, Vec<u8>, Vec<u8>, u32)> {
    let geom = geometries
        .get(geom_entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    separate_attributes(&mut meshes, &geom.handle)?;
    let mesh = meshes
        .get(&geom.handle)
        .ok_or(ProcessingError::GeometryNotFound)?;

    let (positions, dense_indices) = extract_scatter_geometry(mesh)?;
    let face_count = (dense_indices.len() / 3) as u32;
    // a mesh without UVs scatters with uv (0, 0)
    let uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(uv)) => uv.clone(),
        _ => vec![[0.0, 0.0]; positions.len()],
    };

    let mut cum = Vec::with_capacity(face_count as usize);
    let mut total = 0.0_f32;
    for face in 0..face_count as usize {
        let i0 = dense_indices[face * 3] as usize;
        let i1 = dense_indices[face * 3 + 1] as usize;
        let i2 = dense_indices[face * 3 + 2] as usize;
        let p0 = Vec3::from_array(positions[i0]);
        let p1 = Vec3::from_array(positions[i1]);
        let p2 = Vec3::from_array(positions[i2]);
        let area = 0.5 * (p1 - p0).cross(p2 - p0).length();
        total += area;
        cum.push(total);
    }
    if total <= 0.0 {
        return Err(ProcessingError::InvalidArgument(
            "scatter source mesh has zero surface area".to_string(),
        ));
    }
    let inv = 1.0 / total;
    for v in &mut cum {
        *v *= inv;
    }

    let cdf_bytes: Vec<u8> = cum.iter().flat_map(|f| f.to_le_bytes()).collect();
    let indices_bytes: Vec<u8> = dense_indices.iter().flat_map(|i| i.to_le_bytes()).collect();
    let uv_bytes: Vec<u8> = uvs.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
    Ok((cdf_bytes, indices_bytes, uv_bytes, face_count))
}

pub fn prepare_scatter_volume_source(
    In(geom_entity): In<Entity>,
    geometries: Query<&Geometry>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<(Vec<u8>, [f32; 3], [f32; 3], u32)> {
    let geom = geometries
        .get(geom_entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    separate_attributes(&mut meshes, &geom.handle)?;
    let mesh = meshes
        .get(&geom.handle)
        .ok_or(ProcessingError::GeometryNotFound)?;

    let (positions, dense_indices) = extract_scatter_geometry(mesh)?;
    let face_count = (dense_indices.len() / 3) as u32;

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for p in &positions {
        let v = Vec3::from_array(*p);
        min = min.min(v);
        max = max.max(v);
    }

    let indices_bytes: Vec<u8> = dense_indices.iter().flat_map(|i| i.to_le_bytes()).collect();
    Ok((indices_bytes, min.to_array(), max.to_array(), face_count))
}
