pub mod algebra;
pub mod compact;
mod emit;
pub mod grid;
pub mod kernels;
pub mod material;
pub mod neighbors;
pub mod pack;
pub mod point_render;
pub mod reduce;
pub mod scan;
mod scatter;
pub mod sort;

pub use algebra::{
    GEN_GAUSSIAN, GEN_SIGNED, GEN_UNIFORM, MAP_ABS, MAP_AFFINE, MAP_CLAMP, MAP_EQ, MAP_FLOOR,
    MAP_GEQ, MAP_GREATER, MAP_LEQ, MAP_LESS, MAP_LIMIT, MAP_NEGATE, MAP_NEQ, MAP_NORMALIZE,
    MAP_SQRT, MAP_SQUARE, REDUCE_LENGTH, REDUCE_MAX, REDUCE_MEAN, REDUCE_MIN, REDUCE_SUM,
    REDUCE_SUMSQ, combine, extract, generate, lookup, map, mix, pack, reduce_components,
};
pub use compact::compact;
pub use emit::{particles_apply, particles_emit, particles_emit_gpu, particles_gather};
pub use grid::{Grid, GridParams, grid_build, grid_create, grid_destroy, grid_get};
pub use kernels::{
    BOUNDS_CLAMP, BOUNDS_REFLECT, BOUNDS_SOFT, BOUNDS_WRAP, COMBINE_ADD, COMBINE_DIV, COMBINE_MAX,
    COMBINE_MIN, COMBINE_MUL, COMBINE_POW, COMBINE_SUB, FALLOFF_CONST, FALLOFF_CUBIC,
    FALLOFF_INVERSE, FALLOFF_INVERSE_SQUARE, FALLOFF_LINEAR, FALLOFF_QUADRATIC, FALLOFF_SMOOTHSTEP,
    particles_kernel_age, particles_kernel_attr_combine, particles_kernel_attr_linear,
    particles_kernel_attr_lookup1d, particles_kernel_attr_lookup2d, particles_kernel_attr_mix,
    particles_kernel_attract, particles_kernel_bounds_box, particles_kernel_bounds_geometry,
    particles_kernel_bounds_sphere, particles_kernel_drag, particles_kernel_field,
    particles_kernel_force, particles_kernel_impulse, particles_kernel_integrate,
    particles_kernel_noise, particles_kernel_orient, particles_kernel_transform,
    particles_kernel_vortex,
};
pub use neighbors::{
    particles_find_neighbors, particles_neighbor_lists, particles_neighbor_reduce,
};
pub use reduce::{REDUCE_OP_MAX, REDUCE_OP_MIN, REDUCE_OP_SUM, reduce};
pub use scan::prefix_sum_u32;
pub use scatter::{
    ScatterKind, geometry_bounds, particles_scatter_create, particles_scatter_kernel,
    particles_scatter_volume_create, prepare_scatter_source, prepare_scatter_volume_source,
};
pub use sort::bitonic_sort_by_key;

use bevy::asset::RenderAssetUsages;
use bevy::asset::UntypedAssetId;
use bevy::camera::visibility::RenderLayers;
use bevy::mesh::{Indices, VertexAttributeValues};
use bevy::pbr::gpu_instance_batch::GpuInstanceBatchPlugin;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::mesh::allocator::MeshAllocatorSettings;
use bevy::render::render_resource::{BufferDescriptor, BufferUsages};
use bevy::render::renderer::RenderDevice;
use bevy::render::storage::ShaderBuffer;

use processing_core::app_mut;
use processing_core::error::{self, ProcessingError, Result};

use crate::compute;
use crate::geometry::{Attribute, AttributeFormat, Geometry, default_attribute_init};

pub struct ParticlesPlugin;

impl Plugin for ParticlesPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(GpuInstanceBatchPlugin);
        app.add_plugins(pack::ParticlesPackPlugin);
        app.add_plugins(material::ParticlesMaterialPlugin);
        app.add_plugins(kernels::ParticlesKernelsPlugin);
        app.add_plugins(point_render::ParticlesPointRenderPlugin);
    }

    fn finish(&self, app: &mut App) {
        // The mesh allocator emits its GPU buffers before the render device
        // exists, so the STORAGE flag must be set in finish(), not build().
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .world_mut()
            .resource_mut::<MeshAllocatorSettings>()
            .extra_buffer_usages |= BufferUsages::STORAGE;
    }
}

#[derive(Component)]
pub struct Particles {
    pub capacity: u32,
    /// `Attribute` entity to backing `compute::Buffer` entity.
    pub(crate) buffers: HashMap<Entity, Entity>,
    /// Must outlive the per-frame draw: `GpuInstanceBatchReservations` queues
    /// mesh batches one frame behind, so respawning per-frame loses the reservation.
    pub draws: DrawSlots<(AssetId<Mesh>, UntypedAssetId)>,
    pub raster_draws: DrawSlots<point_render::ParticleRasterDraw>,
    pub(crate) connectivity: Option<Connectivity>,
    /// Ring-buffer write cursor; wraps at `capacity`.
    pub emit_head: u32,
    pub(crate) neighbor_lists: Option<NeighborLists>,
    /// The mesh a system made from a `Geometry` came from.
    pub source_mesh: Option<Handle<Mesh>>,
}

/// The `neighbors` (up to `max` indices per particle) and `neighbor_count` attributes.
#[derive(Clone, Copy)]
pub struct NeighborLists {
    pub neighbors: Entity,
    pub count: Entity,
    pub max: u32,
}

#[derive(Clone, Copy)]
pub struct Connectivity {
    pub index_buffer: Entity,
    pub indirect_buffer: Entity,
}

impl Particles {
    pub fn buffer(&self, attribute: Entity) -> Option<Entity> {
        self.buffers.get(&attribute).copied()
    }
}

#[derive(Component, Clone, Copy)]
pub struct ParticlesDraw {
    pub particles: Entity,
}

const KEEP_UPDATES: u32 = 60;

struct DrawSlot<K> {
    entity: Entity,
    key: K,
    layers: RenderLayers,
    used: u32,
}

/// The entities drawing one particle system, reused across updates.
pub struct DrawSlots<K> {
    slots: Vec<DrawSlot<K>>,
    live: usize,
    tick: u32,
}

impl<K> Default for DrawSlots<K> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            live: 0,
            tick: 0,
        }
    }
}

impl<K: PartialEq> DrawSlots<K> {
    /// Reuses matching draws on disjoint render layers.
    pub fn draw<B: Bundle>(
        &mut self,
        commands: &mut Commands,
        key: K,
        layers: &RenderLayers,
        bundle: impl FnOnce() -> B,
        spawn: impl FnOnce(&mut Commands) -> Entity,
    ) {
        if let Some(slot) = self.slots[..self.live]
            .iter_mut()
            .find(|slot| slot.key == key && !slot.layers.intersects(layers))
        {
            slot.layers = slot.layers.union(layers);
            commands.entity(slot.entity).insert(slot.layers.clone());
            return;
        }
        if self.live == self.slots.len() {
            let entity = spawn(commands);
            self.slots.push(DrawSlot {
                entity,
                key,
                layers: layers.clone(),
                used: self.tick,
            });
        } else {
            let slot = &mut self.slots[self.live];
            slot.key = key;
            slot.layers = layers.clone();
            slot.used = self.tick;
        }
        let slot = &self.slots[self.live];
        commands
            .entity(slot.entity)
            .insert((bundle(), slot.layers.clone(), Visibility::Visible));
        self.live += 1;
    }
}

impl<K> DrawSlots<K> {
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.slots.iter().map(|slot| slot.entity)
    }

    fn hide(&mut self, commands: &mut Commands) {
        for slot in &self.slots[..self.live] {
            commands.entity(slot.entity).try_insert(Visibility::Hidden);
        }
        self.live = 0;
        self.tick = self.tick.wrapping_add(1);
        while self
            .slots
            .last()
            .is_some_and(|slot| self.tick.wrapping_sub(slot.used) > KEEP_UPDATES)
        {
            let slot = self.slots.pop().unwrap();
            commands.entity(slot.entity).try_despawn();
        }
    }
}

/// Hides every particle draw once an update has rendered it.
pub fn hide_draws(mut particles: Query<&mut Particles>, mut commands: Commands) {
    for mut particles in &mut particles {
        particles.draws.hide(&mut commands);
        particles.raster_draws.hide(&mut commands);
    }
}

pub fn create(
    In((capacity, attribute_entities)): In<(u32, Vec<Entity>)>,
    mut commands: Commands,
    attributes: Query<&Attribute>,
    mut shader_buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Result<Entity> {
    let mut buffers = HashMap::with_capacity(attribute_entities.len());
    for attr_entity in attribute_entities {
        if buffers.contains_key(&attr_entity) {
            continue;
        }
        let attr = attributes
            .get(attr_entity)
            .map_err(|_| ProcessingError::InvalidEntity)?;
        let per_element = convention_seed_bytes(attr.name, attr.format);
        let elem_size = attr.format.byte_size();
        if per_element.len() != elem_size {
            return Err(ProcessingError::InvalidArgument(format!(
                "attribute '{}' reuses a builtin name with an incompatible format; \
                 declare it with an explicit default",
                attr.name
            )));
        }
        let initial = tile_seed(&per_element, capacity as usize);
        let buffer_entity = make_column(
            &mut commands,
            &mut shader_buffers,
            &render_device,
            &initial,
            attr.format,
        );
        buffers.insert(attr_entity, buffer_entity);
    }

    let entity = commands
        .spawn(Particles {
            capacity,
            buffers,
            draws: DrawSlots::default(),
            raster_draws: DrawSlots::default(),
            connectivity: None,
            emit_head: 0,
            neighbor_lists: None,
            source_mesh: None,
        })
        .id();
    Ok(entity)
}

pub fn create_from_geometry(
    In((geom_entity, attribute_entities)): In<(Entity, Vec<Entity>)>,
    mut commands: Commands,
    geometries: Query<&Geometry>,
    attributes: Query<&Attribute>,
    meshes: Res<Assets<Mesh>>,
    mut shader_buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Result<Entity> {
    let geom = geometries
        .get(geom_entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    let mesh = meshes
        .get(&geom.handle)
        .ok_or(ProcessingError::GeometryNotFound)?;
    let capacity = mesh.count_vertices() as u32;

    let mut buffers = HashMap::with_capacity(attribute_entities.len());
    for attr_entity in attribute_entities {
        if buffers.contains_key(&attr_entity) {
            continue;
        }
        let attr = attributes
            .get(attr_entity)
            .map_err(|_| ProcessingError::InvalidEntity)?;
        let byte_size = capacity as u64 * attr.format.byte_size() as u64;

        let initial = mesh
            .attribute(attr.inner)
            .and_then(|values| attribute_values_to_bytes(values, attr.format))
            .filter(|bytes| bytes.len() == byte_size as usize)
            .unwrap_or_else(|| {
                let per_element = convention_seed_bytes(attr.name, attr.format);
                if per_element.len() == attr.format.byte_size() {
                    tile_seed(&per_element, capacity as usize)
                } else {
                    vec![0u8; byte_size as usize]
                }
            });

        let buffer_entity = make_column(
            &mut commands,
            &mut shader_buffers,
            &render_device,
            &initial,
            attr.format,
        );
        buffers.insert(attr_entity, buffer_entity);
    }

    let connectivity = mesh.indices().map(|indices| {
        let index_data: Vec<u32> = match indices {
            Indices::U16(v) => v.iter().map(|&i| i as u32).collect(),
            Indices::U32(v) => v.clone(),
        };
        let index_buffer = make_buffer_with_usage(
            &mut commands,
            &mut shader_buffers,
            &render_device,
            &u32s_to_bytes(&index_data),
            BufferUsages::INDEX,
        );
        let args = [index_data.len() as u32, 1, 0, 0, 0];
        let indirect_buffer = make_buffer_with_usage(
            &mut commands,
            &mut shader_buffers,
            &render_device,
            &u32s_to_bytes(&args),
            BufferUsages::INDIRECT,
        );
        Connectivity {
            index_buffer,
            indirect_buffer,
        }
    });

    let entity = commands
        .spawn(Particles {
            capacity,
            buffers,
            draws: DrawSlots::default(),
            raster_draws: DrawSlots::default(),
            connectivity,
            emit_head: 0,
            neighbor_lists: None,
            source_mesh: Some(geom.handle.clone()),
        })
        .id();
    Ok(entity)
}

pub fn particles_set_connectivity(
    particles_entity: Entity,
    index_count: u32,
) -> error::Result<Entity> {
    use bevy::render::render_resource::BufferUsages;

    let index_buffer =
        crate::buffer_create_with_usage(index_count as u64 * 4, BufferUsages::INDEX)?;
    let indirect_buffer =
        crate::buffer_create_with_usage(20, BufferUsages::INDIRECT | BufferUsages::STORAGE)?;
    crate::buffer_write(indirect_buffer, u32s_to_bytes(&[index_count, 1, 0, 0, 0]))?;

    let previous = app_mut(|app| {
        crate::access::structural(app, particles_entity)?;
        let mut field = app
            .world_mut()
            .get_mut::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        Ok(field.connectivity.replace(Connectivity {
            index_buffer,
            indirect_buffer,
        }))
    })?;
    if let Some(previous) = previous {
        crate::buffer_destroy(previous.index_buffer)?;
        crate::buffer_destroy(previous.indirect_buffer)?;
    }
    Ok(index_buffer)
}

pub fn particles_connectivity_indirect(particles_entity: Entity) -> error::Result<Entity> {
    app_mut(|app| {
        let field = app
            .world()
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        field
            .connectivity
            .as_ref()
            .map(|c| c.indirect_buffer)
            .ok_or_else(|| {
                error::ProcessingError::InvalidArgument(
                    "particles have no index buffer; call index_buffer() first".to_string(),
                )
            })
    })
}

pub fn particles_reset_indices(particles_entity: Entity) -> error::Result<()> {
    let indirect = particles_connectivity_indirect(particles_entity)?;
    crate::buffer_write(indirect, u32s_to_bytes(&[0, 1, 0, 0, 0]))
}

/// A column buffer holding the tightly packed `initial` elements.
fn make_column(
    commands: &mut Commands,
    shader_buffers: &mut Assets<ShaderBuffer>,
    render_device: &RenderDevice,
    initial: &[u8],
    format: AttributeFormat,
) -> Entity {
    let layout = format.layout();
    make_buffer(
        commands,
        shader_buffers,
        render_device,
        &layout.pad(initial),
        BufferUsages::empty(),
        Some(layout),
    )
}

fn make_buffer_with_usage(
    commands: &mut Commands,
    shader_buffers: &mut Assets<ShaderBuffer>,
    render_device: &RenderDevice,
    initial: &[u8],
    extra_usage: BufferUsages,
) -> Entity {
    make_buffer(
        commands,
        shader_buffers,
        render_device,
        initial,
        extra_usage,
        None,
    )
}

fn make_buffer(
    commands: &mut Commands,
    shader_buffers: &mut Assets<ShaderBuffer>,
    render_device: &RenderDevice,
    initial: &[u8],
    extra_usage: BufferUsages,
    layout: Option<compute::ElementLayout>,
) -> Entity {
    let data_size = initial.len() as u64;
    let byte_size = compute::word_aligned(data_size);
    let mut stored = initial.to_vec();
    stored.resize(byte_size as usize, 0);
    let mut shader_buffer = ShaderBuffer::new(stored, RenderAssetUsages::all());
    shader_buffer.buffer_usage |= extra_usage;
    let handle = shader_buffers.add(shader_buffer);
    let readback = render_device.create_buffer(&BufferDescriptor {
        label: Some("Particles Buffer Readback"),
        size: byte_size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    commands
        .spawn(compute::Buffer {
            handle,
            readback_buffer: readback,
            size: byte_size,
            layout,
            pad: byte_size - data_size,
            synced: true,
            pending: None,
        })
        .id()
}

fn u32s_to_bytes(values: &[u32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(values.len() * 4);
    for &value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn attribute_values_to_bytes(
    values: &VertexAttributeValues,
    format: AttributeFormat,
) -> Option<Vec<u8>> {
    match (format, values) {
        (AttributeFormat::Float, VertexAttributeValues::Float32(v)) => {
            Some(v.iter().flat_map(|f| f.to_le_bytes()).collect())
        }
        (AttributeFormat::Float2, VertexAttributeValues::Float32x2(v)) => Some(
            v.iter()
                .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()))
                .collect(),
        ),
        (AttributeFormat::Float3, VertexAttributeValues::Float32x3(v)) => Some(
            v.iter()
                .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()))
                .collect(),
        ),
        (AttributeFormat::Float4, VertexAttributeValues::Float32x4(v)) => Some(
            v.iter()
                .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()))
                .collect(),
        ),
        _ => None,
    }
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    particles: Query<&Particles>,
) -> Result<()> {
    let p = particles
        .get(entity)
        .map_err(|_| ProcessingError::ParticlesNotFound)?;
    let connectivity = p
        .connectivity
        .map(|c| [c.index_buffer, c.indirect_buffer])
        .into_iter()
        .flatten();
    let lists = p
        .neighbor_lists
        .map(|l| [l.neighbors, l.count])
        .into_iter()
        .flatten();
    for owned in p
        .buffers
        .values()
        .copied()
        .chain(p.draws.entities())
        .chain(p.raster_draws.entities())
        .chain(connectivity)
        .chain(lists)
    {
        commands.entity(owned).try_despawn();
    }
    commands.entity(entity).despawn();
    Ok(())
}

pub enum AttributeSeed {
    Ensure,
    Declare(Option<Vec<u8>>),
}

fn tile_seed(per_element: &[u8], capacity: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(capacity * per_element.len());
    for _ in 0..capacity {
        bytes.extend_from_slice(per_element);
    }
    bytes
}

fn convention_seed_bytes(name: &str, format: AttributeFormat) -> Vec<u8> {
    default_attribute_init(name, format)
        .iter()
        .flat_map(|f| f.to_le_bytes())
        .collect()
}

pub fn materialize_attribute(
    In((particles_entity, attribute_entity, seed)): In<(Entity, Entity, AttributeSeed)>,
    mut commands: Commands,
    mut particles_q: Query<&mut Particles>,
    attributes: Query<&Attribute>,
    meshes: Res<Assets<Mesh>>,
    mut shader_buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Result<Entity> {
    let attr = attributes
        .get(attribute_entity)
        .map_err(|_| ProcessingError::InvalidEntity)?
        .clone();

    let (capacity, from_mesh) = {
        let particles = particles_q
            .get(particles_entity)
            .map_err(|_| ProcessingError::ParticlesNotFound)?;
        let existing = particles.buffer(attribute_entity);
        if let Some(buf) = existing {
            return match seed {
                AttributeSeed::Ensure => Ok(buf),
                AttributeSeed::Declare(_) => Err(ProcessingError::InvalidArgument(format!(
                    "particles already have attribute '{}'",
                    attr.name
                ))),
            };
        }
        let capacity = particles.capacity as usize;
        let from_mesh = particles
            .source_mesh
            .as_ref()
            .and_then(|handle| meshes.get(handle))
            .and_then(|mesh| mesh.attribute(attr.inner))
            .and_then(|values| attribute_values_to_bytes(values, attr.format))
            .filter(|bytes| bytes.len() == capacity * attr.format.byte_size());
        (capacity, from_mesh)
    };

    let elem_size = attr.format.byte_size();
    let per_element = match &seed {
        AttributeSeed::Declare(Some(default_bytes)) => {
            if default_bytes.len() != elem_size {
                return Err(ProcessingError::InvalidArgument(format!(
                    "default value byte size {} does not match attribute '{}' format byte size {}",
                    default_bytes.len(),
                    attr.name,
                    elem_size,
                )));
            }
            default_bytes.clone()
        }
        AttributeSeed::Ensure | AttributeSeed::Declare(None) => {
            let seed = convention_seed_bytes(attr.name, attr.format);
            if seed.len() != elem_size {
                return Err(ProcessingError::InvalidArgument(format!(
                    "attribute '{}' reuses a builtin name with an incompatible format; \
                     declare it with an explicit default",
                    attr.name
                )));
            }
            seed
        }
    };

    // an explicit default wins over the mesh's data
    let initial = match (&seed, from_mesh) {
        (AttributeSeed::Declare(Some(_)), _) | (_, None) => tile_seed(&per_element, capacity),
        (_, Some(bytes)) => bytes,
    };
    let buffer_entity = make_column(
        &mut commands,
        &mut shader_buffers,
        &render_device,
        &initial,
        attr.format,
    );
    particles_q
        .get_mut(particles_entity)
        .map_err(|_| ProcessingError::ParticlesNotFound)?
        .buffers
        .insert(attribute_entity, buffer_entity);
    Ok(buffer_entity)
}

pub fn particles_create(capacity: u32, attribute_entities: Vec<Entity>) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(create, (capacity, attribute_entities))
            .unwrap()
    })
}

pub fn particles_create_from_geometry(
    geometry_entity: Entity,
    attribute_entities: Vec<Entity>,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(create_from_geometry, (geometry_entity, attribute_entities))
            .unwrap()
    })
}

pub fn particles_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        crate::destroy::request(
            app.world_mut(),
            entity,
            crate::destroy::DestroyKind::Particles,
        )
    })
}

pub fn particles_attributes(
    entity: Entity,
) -> error::Result<Vec<(String, AttributeFormat, Entity)>> {
    app_mut(|app| {
        let world = app.world();
        let particles = world
            .get::<Particles>(entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?;
        let mut out = Vec::with_capacity(particles.buffers.len());
        for (&attribute_entity, &buffer_entity) in &particles.buffers {
            if let Some(attribute) = world.get::<Attribute>(attribute_entity) {
                out.push((attribute.name.to_string(), attribute.format, buffer_entity));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    })
}

pub fn particles_capacity(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<Particles>(entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?
            .capacity)
    })
}

pub fn particles_buffer(entity: Entity, attribute_entity: Entity) -> error::Result<Option<Entity>> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<Particles>(entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?
            .buffer(attribute_entity))
    })
}

pub fn particles_ensure_attribute(
    particles_entity: Entity,
    attribute_entity: Entity,
) -> error::Result<Entity> {
    app_mut(|app| {
        let existing = app
            .world()
            .get::<Particles>(particles_entity)
            .ok_or(error::ProcessingError::ParticlesNotFound)?
            .buffer(attribute_entity);
        if let Some(buffer) = existing {
            return Ok(buffer);
        }
        crate::access::structural(app, particles_entity)?;
        app.world_mut()
            .run_system_cached_with(
                materialize_attribute,
                (particles_entity, attribute_entity, AttributeSeed::Ensure),
            )
            .unwrap()
    })
}

pub fn particles_attribute_add(
    particles_entity: Entity,
    attribute_entity: Entity,
    default: Option<crate::shader_value::ShaderValue>,
) -> error::Result<()> {
    let default_bytes = match default {
        None => None,
        Some(v) => Some(v.to_bytes().ok_or_else(|| {
            error::ProcessingError::InvalidArgument(
                "default must be a scalar/vector ShaderValue, not a Buffer/Texture/Mesh*"
                    .to_string(),
            )
        })?),
    };
    app_mut(|app| {
        crate::access::structural(app, particles_entity)?;
        app.world_mut()
            .run_system_cached_with(
                materialize_attribute,
                (
                    particles_entity,
                    attribute_entity,
                    AttributeSeed::Declare(default_bytes),
                ),
            )
            .unwrap()
            .map(|_| ())
    })
}
