use std::collections::HashSet;
use std::sync::Mutex;

use bevy::prelude::*;

use processing_core::app_mut;
use processing_core::error;

use crate::compute::Compute;
use crate::geometry;
use crate::particles::grid::grid_build;
use crate::particles::kernels::KernelRequires;
use crate::particles::{Particles, particles_ensure_attribute};
use crate::shader_value::ShaderValue;
use crate::{buffer_write_element, compute_create, compute_dispatch, compute_set, shader_load};
use bevy_naga_reflect::reflect::ParameterCategory;

const WORKGROUP_SIZE: u32 = 64;
/// The neighbor kernels' count operation.
const OP_COUNT: u32 = 2;

/// Creates every column `compute_entity` reads or writes that the system doesn't have yet.
fn ensure_columns(particles_entity: Entity, compute_entity: Entity) -> error::Result<()> {
    let (required, missing) = app_mut(|app| {
        let world = app.world();
        let required = world
            .get::<KernelRequires>(compute_entity)
            .map(|r| r.0.clone())
            .unwrap_or_default();
        let compute = world
            .get::<Compute>(compute_entity)
            .ok_or(error::ProcessingError::ComputeNotFound)?;
        let particles = world
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        let have: HashSet<&str> = particles
            .buffers
            .keys()
            .filter_map(|&e| world.get::<geometry::Attribute>(e).map(|a| a.name))
            .chain(
                particles
                    .neighbor_lists
                    .map(|_| ["neighbors", "neighbor_count"])
                    .into_iter()
                    .flatten(),
            )
            .collect();
        let missing: Vec<String> = compute
            .shader
            .reflection()
            .parameters()
            .filter(|p| matches!(p.category(), ParameterCategory::Storage { .. }))
            .filter_map(|p| p.name().map(str::to_string))
            .filter(|name| {
                !have.contains(name.as_str())
                    && (compute.shader.buffer_handle(name).is_none()
                        || compute.column_bindings.contains(name))
                    && !compute.mesh_bindings.contains_key(name)
            })
            .collect();
        Ok((required, missing))
    })?;

    for attr_entity in required {
        particles_ensure_attribute(particles_entity, attr_entity)?;
    }
    for name in missing {
        let attr = crate::geometry_attribute_find(name.as_str())?.ok_or_else(|| {
            error::ProcessingError::InvalidArgument(format!(
                "the shader uses a column named `{name}` that these particles don't have. \
                 Create the column before applying it"
            ))
        })?;
        particles_ensure_attribute(particles_entity, attr)?;
    }
    Ok(())
}

/// Binds the shader's storage arrays to the matching columns, except those the sketch bound itself.
fn bind_columns(compute_entity: Entity, buffers: Vec<(String, Entity)>) -> error::Result<()> {
    let columns: Vec<(String, Entity)> = app_mut(|app| {
        let compute = app
            .world()
            .get::<Compute>(compute_entity)
            .ok_or(error::ProcessingError::ComputeNotFound)?;
        let reflection = compute.shader.reflection();
        Ok(buffers
            .into_iter()
            .filter(|(name, _)| {
                reflection.parameter(name).is_some_and(|param| {
                    matches!(param.category(), ParameterCategory::Storage { .. })
                })
            })
            .filter(|(name, _)| {
                !compute.mesh_bindings.contains_key(name.as_str())
                    && (compute.shader.buffer_handle(name).is_none()
                        || compute.column_bindings.contains(name.as_str()))
            })
            .collect())
    })?;
    for (name, buf_entity) in columns {
        compute_set(
            compute_entity,
            name.as_str(),
            ShaderValue::Buffer(buf_entity),
        )?;
        app_mut(|app| {
            app.world_mut()
                .get_mut::<Compute>(compute_entity)
                .ok_or(error::ProcessingError::ComputeNotFound)?
                .column_bindings
                .insert(name);
            Ok(())
        })?;
    }
    Ok(())
}

pub fn particles_emit_gpu(
    particles_entity: Entity,
    count: u32,
    compute_entity: Entity,
) -> error::Result<()> {
    if count == 0 {
        return Ok(());
    }

    ensure_columns(particles_entity, compute_entity)?;

    let (capacity, head, buffers) = app_mut(|app| {
        let world = app.world();
        let field = world
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        if count > field.capacity {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "particles_emit_gpu count={} exceeds field capacity {}",
                count, field.capacity
            )));
        }
        let mut buffers: Vec<(String, Entity)> = Vec::with_capacity(field.buffers.len());
        for (&attr_entity, &buf_entity) in &field.buffers {
            let attr = world
                .get::<geometry::Attribute>(attr_entity)
                .ok_or(error::ProcessingError::InvalidEntity)?;
            buffers.push((attr.name.to_string(), buf_entity));
        }
        Ok((field.capacity, field.emit_head, buffers))
    })?;

    bind_columns(compute_entity, buffers)?;

    for (name, value) in [
        ("emit_base", ShaderValue::UInt(head)),
        ("emit_count", ShaderValue::UInt(count)),
        ("emit_capacity", ShaderValue::UInt(capacity)),
    ] {
        match compute_set(compute_entity, name, value) {
            Ok(()) => {}
            Err(error::ProcessingError::UnknownShaderProperty(_)) => {}
            Err(e) => return Err(e),
        }
    }

    let workgroup_count = count.div_ceil(WORKGROUP_SIZE);
    compute_dispatch(compute_entity, workgroup_count, 1, 1)?;

    app_mut(|app| {
        let mut field = app
            .world_mut()
            .get_mut::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        field.emit_head = (field.emit_head + count) % field.capacity;
        Ok(())
    })
}

pub fn particles_emit(
    particles_entity: Entity,
    n: u32,
    attribute_data: Vec<(Entity, Vec<u8>)>,
) -> error::Result<()> {
    if n == 0 {
        return Ok(());
    }

    let (capacity, head, attr_specs) = app_mut(|app| {
        let world = app.world();
        let field = world
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        if n > field.capacity {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "particles_emit n={} exceeds field capacity {}",
                n, field.capacity
            )));
        }
        let mut specs: Vec<(Entity, u32, Entity)> = Vec::with_capacity(attribute_data.len());
        for (attr_entity, _) in &attribute_data {
            let attr = world
                .get::<geometry::Attribute>(*attr_entity)
                .ok_or(error::ProcessingError::InvalidEntity)?;
            let buf = field.buffer(*attr_entity).ok_or_else(|| {
                error::ProcessingError::InvalidArgument(format!(
                    "particles have no buffer for attribute {:?}",
                    attr_entity
                ))
            })?;
            specs.push((*attr_entity, attr.format.byte_size() as u32, buf));
        }
        Ok((field.capacity, field.emit_head, specs))
    })?;

    for ((_, bytes), &(_, byte_size, buf)) in attribute_data.iter().zip(attr_specs.iter()) {
        let expected = (n as usize) * (byte_size as usize);
        if bytes.len() != expected {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "expected {} bytes ({} particles * {} bytes), got {}",
                expected,
                n,
                byte_size,
                bytes.len()
            )));
        }
        let first_chunk_n = (capacity - head).min(n);
        let split = (first_chunk_n as usize) * (byte_size as usize);
        let first_offset = (head as u64) * (byte_size as u64);
        buffer_write_element(buf, first_offset, bytes[..split].to_vec())?;
        if first_chunk_n < n {
            buffer_write_element(buf, 0, bytes[split..].to_vec())?;
        }
    }

    app_mut(|app| {
        let mut field = app
            .world_mut()
            .get_mut::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        field.emit_head = (field.emit_head + n) % field.capacity;
        Ok(())
    })
}

static NEIGHBOR_COMPUTE: Mutex<Option<Entity>> = Mutex::new(None);

fn neighbor_compute() -> error::Result<Entity> {
    let mut guard = NEIGHBOR_COMPUTE.lock().unwrap();
    if let Some(entity) = *guard {
        return Ok(entity);
    }
    let shader = shader_load("embedded://processing_render/particles/kernels/neighbor.wgsl")?;
    let entity = compute_create(shader)?;
    crate::compute::view_flat(entity)?;
    *guard = Some(entity);
    Ok(entity)
}

pub fn particles_gather(
    particles_entity: Entity,
    grid: Entity,
    source: Entity,
    out: Entity,
    op: u32,
    radius: f32,
    falloff_mode: u32,
    components: u32,
) -> error::Result<()> {
    let (position, capacity) = app_mut(|app| {
        let world = app.world();
        let builtins = world.resource::<geometry::BuiltinAttributes>();
        let field = world
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        let position = field.buffer(builtins.position).ok_or_else(|| {
            error::ProcessingError::InvalidArgument(
                "apply(neighbor) requires a `position` attribute".to_string(),
            )
        })?;
        Ok((position, field.capacity))
    })?;

    if out == source || out == position {
        return Err(error::ProcessingError::InvalidArgument(
            "apply(neighbor): `out` must be a distinct buffer from the source and \
             position (in-place gather is a read/write hazard)"
                .to_string(),
        ));
    }

    grid_build(grid, position)?;
    let neighbor = neighbor_compute()?;
    compute_set(neighbor, "grid", ShaderValue::Grid(grid))?;
    compute_set(neighbor, "position", ShaderValue::Buffer(position))?;
    compute_set(neighbor, "source", ShaderValue::Buffer(source))?;
    compute_set(neighbor, "out", ShaderValue::Buffer(out))?;
    compute_set(neighbor, "radius", ShaderValue::Float(radius))?;
    compute_set(neighbor, "op", ShaderValue::UInt(op))?;
    compute_set(neighbor, "falloff_mode", ShaderValue::UInt(falloff_mode))?;
    compute_set(neighbor, "components", ShaderValue::UInt(components))?;
    // a count reads no `source`, and its `out` is one float per particle
    let stride = match op {
        OP_COUNT => 1,
        _ => {
            let stride = crate::compute::float_stride(source, components)?;
            crate::particles::algebra::same_stride("neighbors", out, components, stride)?;
            stride
        }
    };
    compute_set(neighbor, "stride", ShaderValue::UInt(stride))?;

    compute_dispatch(neighbor, capacity.div_ceil(WORKGROUP_SIZE), 1, 1)
}

/// Runs a compute over every particle. A shader stands for the compute made from it.
pub fn particles_apply(particles_entity: Entity, compute_entity: Entity) -> error::Result<()> {
    let compute_entity = app_mut(|app| {
        if app
            .world()
            .get::<crate::material::custom::Shader>(compute_entity)
            .is_some()
        {
            return crate::compute::for_shader(app, compute_entity);
        }
        Ok(compute_entity)
    })?;
    ensure_columns(particles_entity, compute_entity)?;

    let (capacity, buffers) = app_mut(|app| {
        let world = app.world();
        let field = world
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        let mut buffers: Vec<(String, Entity)> = Vec::with_capacity(field.buffers.len() + 2);
        for (&attr_entity, &buf_entity) in &field.buffers {
            let attr = world
                .get::<geometry::Attribute>(attr_entity)
                .ok_or(error::ProcessingError::InvalidEntity)?;
            buffers.push((attr.name.to_string(), buf_entity));
        }
        if let Some(lists) = field.neighbor_lists {
            buffers.push(("neighbors".to_string(), lists.neighbors));
            buffers.push(("neighbor_count".to_string(), lists.count));
        }
        Ok((field.capacity, buffers))
    })?;

    bind_columns(compute_entity, buffers)?;

    let workgroup_count = capacity.div_ceil(WORKGROUP_SIZE);
    compute_dispatch(compute_entity, workgroup_count, 1, 1)
}
