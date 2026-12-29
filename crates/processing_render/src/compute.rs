use std::collections::{BTreeSet, HashMap, HashSet};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::mesh::MeshVertexAttribute;
use bevy::{
    prelude::*,
    render::{
        RenderApp,
        mesh::{RenderMesh, allocator::MeshAllocator},
        render_asset::RenderAssets,
        render_resource::{
            BindGroupLayoutDescriptor, Buffer as WgpuBuffer, BufferDescriptor, BufferUsages,
            COPY_BUFFER_ALIGNMENT, CachedComputePipelineId, CachedPipelineState, CommandEncoder,
            CommandEncoderDescriptor, ComputePassDescriptor, ComputePipelineDescriptor, MapMode,
            OwnedBindingResource, PipelineCache, PollType,
        },
        renderer::{RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer, ShaderBufferData},
        texture::GpuImage,
    },
};

use bevy_naga_reflect::dynamic_shader::DynamicShader;
use bevy_naga_reflect::reflect::ParameterCategory;

use crate::geometry::{Attribute, Geometry};
use crate::material::custom::Shader;
use crate::{access, compute_camera, graphics, image};
use processing_core::error::{ProcessingError, Result as ProcessingResult};

pub struct ComputePlugin;

/// The compute `shader_compute` runs for each shader, keyed by the shader.
#[derive(Resource, Default)]
pub struct ComputeRegistry {
    pub(crate) by_shader: HashMap<Entity, Entity>,
}

impl Plugin for ComputePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ComputeRegistry>();
        if let Some(render_app) = app.get_sub_app_mut(bevy::render::RenderApp) {
            render_app
                .init_resource::<UpdateUploads>()
                .add_systems(
                    bevy::render::ExtractSchedule,
                    (image::upload_pending, extract_uploads).chain(),
                )
                .add_systems(
                    bevy::render::Render,
                    write_uploads
                        .in_set(bevy::render::RenderSystems::PrepareResources)
                        .after(bevy::render::RenderSystems::PrepareAssets),
                );
        }
    }
}

/// One buffer element: `size` bytes of data every `stride` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementLayout {
    pub size: u32,
    pub stride: u32,
}

impl ElementLayout {
    /// `components` 4-byte scalars, spaced as WGSL spaces them in an array.
    pub fn of(components: u32) -> Self {
        let size = components * 4;
        Self {
            size,
            stride: if components == 3 { 16 } else { size },
        }
    }

    pub fn components(self) -> u32 {
        self.size / 4
    }

    pub fn padded(self) -> bool {
        self.stride != self.size
    }

    /// Tight elements spaced out to the stride.
    pub fn pad(self, tight: &[u8]) -> Vec<u8> {
        if !self.padded() {
            return tight.to_vec();
        }
        let (size, stride) = (self.size as usize, self.stride as usize);
        let mut stored = vec![0u8; tight.len() / size * stride];
        for (element, slot) in tight
            .chunks_exact(size)
            .zip(stored.chunks_exact_mut(stride))
        {
            slot[..size].copy_from_slice(element);
        }
        stored
    }

    /// The stored bytes holding `len` data bytes at `offset`.
    pub fn stored_range(self, offset: u64, len: u64) -> ProcessingResult<(u64, u64)> {
        if !self.padded() {
            return Ok((offset, len));
        }
        let size = self.size as u64;
        if !offset.is_multiple_of(size) || !len.is_multiple_of(size) {
            return Err(ProcessingError::InvalidArgument(format!(
                "offset {offset} and length {len} must cover whole {size}-byte elements"
            )));
        }
        let stride = self.stride as u64;
        Ok((offset / size * stride, len / size * stride))
    }

    /// Stored elements with the spacing removed.
    pub fn unpad(self, stored: &[u8]) -> Vec<u8> {
        if !self.padded() {
            return stored.to_vec();
        }
        let (size, stride) = (self.size as usize, self.stride as usize);
        stored
            .chunks_exact(stride)
            .flat_map(|slot| &slot[..size])
            .copied()
            .collect()
    }
}

/// `size` rounded up to the whole words the GPU copies in.
pub fn word_aligned(size: u64) -> u64 {
    size.next_multiple_of(COPY_BUFFER_ALIGNMENT)
}

/// A kernel whose scalar arrays index typed buffers by their stride.
#[derive(Component)]
pub struct FlatView;

#[derive(Component)]
#[component(on_insert = access::own_buffer, on_discard = access::disown_buffer)]
pub struct Buffer {
    pub handle: Handle<ShaderBuffer>,
    pub readback_buffer: WgpuBuffer,
    /// Bytes in storage.
    pub size: u64,
    /// `None` for a buffer of raw bytes.
    pub layout: Option<ElementLayout>,
    /// Bytes past the data that round the stored size up to a whole word.
    pub pad: u64,
    pub(crate) synced: bool,
    /// Bytes written to the CPU copy and not yet to the GPU.
    pub(crate) pending: Option<(u64, u64)>,
}

impl Buffer {
    /// Bytes of data, without element spacing.
    pub fn data_size(&self) -> u64 {
        match self.layout {
            Some(layout) => self.size / layout.stride as u64 * layout.size as u64,
            None => self.size - self.pad,
        }
    }

    /// The stored bytes holding `len` data bytes at `offset`.
    pub fn stored_range(&self, offset: u64, len: u64) -> ProcessingResult<(u64, u64)> {
        match self.layout {
            Some(layout) => layout.stored_range(offset, len),
            None => Ok((offset, len)),
        }
    }
}

/// Lets the scalar arrays of `compute` view typed buffers of wider elements.
pub(crate) fn view_flat(compute: Entity) -> ProcessingResult<()> {
    processing_core::app_mut(|app| {
        app.world_mut().entity_mut(compute).insert(FlatView);
        Ok(())
    })
}

/// The floats of data per element of `buffer` and the floats from one element to the next.
pub(crate) fn float_spacing(buffer: Entity) -> ProcessingResult<(u32, u32)> {
    Ok(match crate::buffer_layout(buffer)? {
        Some(layout) => (layout.components(), layout.stride / 4),
        None => (1, 1),
    })
}

/// The floats from one `components`-wide element of `buffer` to the next.
pub(crate) fn float_stride(buffer: Entity, components: u32) -> ProcessingResult<u32> {
    match crate::buffer_layout(buffer)? {
        None => Ok(components),
        Some(layout) if layout.components() == components => Ok(layout.stride / 4),
        Some(layout) => Err(ProcessingError::InvalidArgument(format!(
            "the buffer holds {}-component elements, not {components}-component ones",
            layout.components()
        ))),
    }
}

/// Buffers with CPU writes waiting to go to the GPU.
#[derive(Resource, Default)]
pub(crate) struct PendingUploads(bevy::ecs::entity::EntityHashSet);

/// Updates the CPU copy and marks the written range dirty.
pub(crate) fn write_cpu(
    world: &mut World,
    entity: Entity,
    offset: u64,
    data: &[u8],
) -> ProcessingResult<()> {
    let id = world
        .get::<Buffer>(entity)
        .ok_or(ProcessingError::BufferNotFound)?
        .handle
        .id();
    let mut buffers = world.resource_mut::<Assets<ShaderBuffer>>();
    let asset = buffers
        .get_mut_untracked(id)
        .ok_or(ProcessingError::BufferNotFound)?;
    patch_asset(asset, offset, data)?;
    let end = offset + data.len() as u64;
    let mut buffer = world
        .get_mut::<Buffer>(entity)
        .ok_or(ProcessingError::BufferNotFound)?;
    buffer.pending = Some(match buffer.pending {
        Some((start, stop)) => (start.min(offset), stop.max(end)),
        None => (offset, end),
    });
    world.resource_mut::<PendingUploads>().0.insert(entity);
    Ok(())
}

/// Bytes written at `offset` of a buffer asset.
pub struct BufferWrite {
    pub handle: Handle<ShaderBuffer>,
    pub offset: u64,
    pub data: Vec<u8>,
}

fn take_pending(world: &mut World, entities: Option<&[Entity]>) -> Vec<BufferWrite> {
    let waiting: Vec<Entity> = {
        let pending = &world.resource::<PendingUploads>().0;
        match entities {
            Some(entities) => entities
                .iter()
                .copied()
                .filter(|entity| pending.contains(entity))
                .collect(),
            None => pending.iter().copied().collect(),
        }
    };
    let mut writes = Vec::with_capacity(waiting.len());
    for entity in waiting {
        world.resource_mut::<PendingUploads>().0.remove(&entity);
        let Some(mut buffer) = world.get_mut::<Buffer>(entity) else {
            continue;
        };
        let Some((start, end)) = buffer.pending.take() else {
            continue;
        };
        let handle = buffer.handle.clone();
        let Some(bytes) = world
            .resource::<Assets<ShaderBuffer>>()
            .get(&handle)
            .and_then(shader_buffer_bytes)
            .map(|bytes| bytes[start as usize..end as usize].to_vec())
        else {
            continue;
        };
        writes.push(BufferWrite {
            handle,
            offset: start,
            data: bytes,
        });
    }
    writes
}

/// Sends the CPU writes waiting in `entities`, or in every buffer, to the GPU now.
pub(crate) fn upload_pending(app: &mut App, entities: Option<&[Entity]>) {
    let writes = take_pending(app.world_mut(), entities);
    let render_world = app.sub_app_mut(bevy::render::RenderApp).world_mut();
    for write in &writes {
        render_world
            .run_system_cached_with(write_buffer_gpu, write)
            .unwrap();
    }
}

/// The CPU writes an update sends to the GPU before its passes run.
#[derive(Resource, Default)]
struct UpdateUploads(Vec<BufferWrite>);

fn extract_uploads(
    mut main_world: ResMut<bevy::render::MainWorld>,
    mut uploads: ResMut<UpdateUploads>,
) {
    uploads.0 = take_pending(&mut main_world, None);
}

fn write_uploads(
    mut uploads: ResMut<UpdateUploads>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    render_queue: Res<RenderQueue>,
) {
    for BufferWrite {
        handle,
        offset,
        data,
    } in uploads.0.drain(..)
    {
        if let Some(gpu_buffer) = gpu_buffers.get(&handle) {
            render_queue.write_buffer(&gpu_buffer.buffer, offset, &data);
        }
    }
}

fn readback_buffer(device: &RenderDevice, size: u64) -> WgpuBuffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("Buffer Readback"),
        size,
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

pub fn create_buffer(
    In((data_size, layout)): In<(u64, Option<ElementLayout>)>,
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Entity {
    let size = word_aligned(data_size);
    let handle = buffers.add(ShaderBuffer::new(
        vec![0u8; size as usize],
        RenderAssetUsages::all(),
    ));
    commands
        .spawn(Buffer {
            handle,
            readback_buffer: readback_buffer(&render_device, size),
            size,
            layout,
            pad: size - data_size,
            synced: true,
            pending: None,
        })
        .id()
}

pub fn create_buffer_with_usage(
    In((data_size, extra_usage)): In<(u64, BufferUsages)>,
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Entity {
    let size = word_aligned(data_size);
    let mut shader_buffer = ShaderBuffer::new(vec![0u8; size as usize], RenderAssetUsages::all());
    shader_buffer.buffer_usage |= extra_usage;
    let handle = buffers.add(shader_buffer);
    commands
        .spawn(Buffer {
            handle,
            readback_buffer: readback_buffer(&render_device, size),
            size,
            layout: None,
            pad: size - data_size,
            synced: true,
            pending: None,
        })
        .id()
}

pub fn create_buffer_with_data(
    In((mut data, layout)): In<(Vec<u8>, Option<ElementLayout>)>,
    mut commands: Commands,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    render_device: Res<RenderDevice>,
) -> Entity {
    let data_size = data.len() as u64;
    let size = word_aligned(data_size);
    data.resize(size as usize, 0);
    let handle = buffers.add(ShaderBuffer::new(data, RenderAssetUsages::all()));
    commands
        .spawn(Buffer {
            handle,
            readback_buffer: readback_buffer(&render_device, size),
            size,
            layout,
            pad: size - data_size,
            synced: true,
            pending: None,
        })
        .id()
}

/// Writes `write` to buffer `entity`, in order with the GPU work queued so far.
pub(crate) fn write(app: &mut App, entity: Entity, write: BufferWrite) -> ProcessingResult<()> {
    let on_gpu = prepared(app, &write.handle);
    let aligned = write.offset.is_multiple_of(COPY_BUFFER_ALIGNMENT)
        && (write.data.len() as u64).is_multiple_of(COPY_BUFFER_ALIGNMENT);
    let set = access::AccessSet::writing(app.world(), entity);
    match access::plan(app, &set, on_gpu && aligned)? {
        access::Plan::Now => {}
        access::Plan::Pump => graphics::pump(app),
        access::Plan::Ordered => return queue_write(app, entity, write, &set),
    }
    write_now(app, entity, write, on_gpu)
}

fn prepared(app: &App, handle: &Handle<ShaderBuffer>) -> bool {
    app.sub_app(bevy::render::RenderApp)
        .world()
        .resource::<RenderAssets<GpuShaderBuffer>>()
        .get(handle)
        .is_some()
}

fn queue_write(
    app: &mut App,
    entity: Entity,
    write: BufferWrite,
    set: &access::AccessSet,
) -> ProcessingResult<()> {
    let computed = access::computed(app.world(), set);
    upload_pending(app, Some(&[entity]));
    let mut buffer = app
        .world_mut()
        .get_mut::<Buffer>(entity)
        .ok_or(ProcessingError::BufferNotFound)?;
    if computed {
        buffer.synced = false;
    }
    let synced = buffer.synced;
    if synced {
        app.world_mut()
            .run_system_cached_with(patch_buffer_asset, &write)
            .unwrap()?;
    }
    compute_camera::queue_buffer_write(app, entity, write.handle, write.offset, write.data, synced);
    Ok(())
}

fn write_now(
    app: &mut App,
    entity: Entity,
    write: BufferWrite,
    on_gpu: bool,
) -> ProcessingResult<()> {
    let synced = app
        .world()
        .get::<Buffer>(entity)
        .ok_or(ProcessingError::BufferNotFound)?
        .synced;
    if on_gpu && synced {
        return write_cpu(app.world_mut(), entity, write.offset, &write.data);
    }
    let uploaded = app
        .sub_app_mut(bevy::render::RenderApp)
        .world_mut()
        .run_system_cached_with(write_buffer_gpu, &write)
        .unwrap();
    if uploaded && !synced {
        return Ok(());
    }
    let world = app.world_mut();
    if uploaded {
        world.run_system_cached_with(patch_buffer_asset, &write)
    } else {
        world.run_system_cached_with(write_buffer_asset, &write)
    }
    .unwrap()
}

/// Writes to the GPU buffer, false if it isn't prepared yet.
pub fn write_buffer_gpu(
    InRef(write): InRef<BufferWrite>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    render_queue: Res<RenderQueue>,
) -> bool {
    let Some(gpu_buffer) = gpu_buffers.get(&write.handle) else {
        return false;
    };
    render_queue.write_buffer(&gpu_buffer.buffer, write.offset, &write.data);
    true
}

/// Writes to the buffer's asset, so the asset re-uploads.
pub fn write_buffer_asset(
    InRef(write): InRef<BufferWrite>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) -> ProcessingResult<()> {
    let mut asset = buffers
        .get_mut(&write.handle)
        .ok_or(ProcessingError::BufferNotFound)?;
    patch_asset(&mut asset, write.offset, &write.data)
}

/// Writes to the buffer's asset without re-uploading it.
pub fn patch_buffer_asset(
    InRef(write): InRef<BufferWrite>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) -> ProcessingResult<()> {
    let asset = buffers
        .get_mut_untracked(write.handle.id())
        .ok_or(ProcessingError::BufferNotFound)?;
    patch_asset(asset, write.offset, &write.data)
}

/// The CPU copy of a buffer's contents, if it has one.
pub fn shader_buffer_bytes(asset: &ShaderBuffer) -> Option<&[u8]> {
    match &asset.data {
        ShaderBufferData::Initialized { data, .. } => Some(data.as_slice()),
        ShaderBufferData::Uninitialized(_) => None,
    }
}

fn patch_asset(asset: &mut ShaderBuffer, offset: u64, data: &[u8]) -> ProcessingResult<()> {
    let ShaderBufferData::Initialized { data: dst, .. } = &mut asset.data else {
        return Err(ProcessingError::BufferNotFound);
    };
    let dst = dst.as_mut_slice();
    let start = offset as usize;
    dst[start..start + data.len()].copy_from_slice(data);
    Ok(())
}

/// caller must write bytes back via `get_mut_untracked` to avoid triggering
/// a re-upload.
pub fn read_buffer_gpu(
    In((handle, readback_buffer, size)): In<(Handle<ShaderBuffer>, WgpuBuffer, u64)>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) -> ProcessingResult<Vec<u8>> {
    let gpu_buffer = &gpu_buffers
        .get(&handle)
        .ok_or(ProcessingError::BufferNotFound)?
        .buffer;

    let mut encoder = render_device.create_command_encoder(&CommandEncoderDescriptor::default());
    encoder.copy_buffer_to_buffer(gpu_buffer, 0, &readback_buffer, 0, size);
    render_queue.submit(std::iter::once(encoder.finish()));

    let buffer_slice = readback_buffer.slice(0..size);
    let (s, r) = crossbeam_channel::bounded(1);
    buffer_slice.map_async(MapMode::Read, move |result| {
        let _ = s.send(result);
    });
    render_device
        .poll(PollType::wait_indefinitely())
        .map_err(|e| ProcessingError::BufferMapError(format!("poll failed: {e}")))?;
    r.recv()
        .map_err(|e| ProcessingError::BufferMapError(format!("map channel closed: {e}")))?
        .map_err(|e| ProcessingError::BufferMapError(format!("map failed: {e}")))?;

    let bytes = buffer_slice
        .get_mapped_range()
        .map_err(|e| ProcessingError::BufferMapError(format!("map range failed: {e}")))?
        .to_vec();
    readback_buffer.unmap();
    Ok(bytes)
}

/// The CPU copies of buffers and images, by the asset they mirror.
#[derive(SystemParam)]
pub(crate) struct CpuCopies<'w, 's> {
    owners: Res<'w, access::AssetOwners>,
    buffers: Query<'w, 's, &'static mut Buffer>,
    images: Query<'w, 's, &'static mut image::Image>,
}

impl CpuCopies<'_, '_> {
    /// Marks the CPU copies of the buffers and images in `written` as stale.
    fn invalidate(&mut self, written: impl IntoIterator<Item = access::ResourceId>) {
        use access::ResourceId;
        for id in written {
            let Some(owner) = self.owners.get(&id) else {
                continue;
            };
            match id {
                ResourceId::Buffer(_) => {
                    if let Ok(mut buffer) = self.buffers.get_mut(owner)
                        && buffer.synced
                    {
                        buffer.synced = false;
                    }
                }
                ResourceId::Image(_) => {
                    if let Ok(mut image) = self.images.get_mut(owner)
                        && image.coherence != image::Coherence::GpuAhead
                    {
                        image.coherence = image::Coherence::GpuAhead;
                    }
                }
                _ => {}
            }
        }
    }
}

/// Invalidates CPU copies of the GPU writes the update just extracted.
pub(crate) fn invalidate_gpu_writes(
    mut queued: ResMut<access::QueuedAccess>,
    mut copies: CpuCopies,
) {
    copies.invalidate(queued.take_gpu_writes());
}

/// Marks the CPU copies of the buffers and images in `written` as stale.
pub(crate) fn invalidate(In(written): In<Vec<access::ResourceId>>, mut copies: CpuCopies) {
    copies.invalidate(written);
}

pub fn destroy_buffer(In(entity): In<Entity>, mut commands: Commands) -> ProcessingResult<()> {
    commands.entity(entity).despawn();
    Ok(())
}

#[derive(Clone, Copy)]
pub enum MeshBindingRef {
    Attribute { geom: Entity, attribute: Entity },
    Index { geom: Entity },
}

#[derive(Clone)]
pub enum ResolvedMeshBinding {
    Attribute {
        mesh: Handle<Mesh>,
        attribute: MeshVertexAttribute,
    },
    Index {
        mesh: Handle<Mesh>,
    },
}

#[derive(Component)]
#[require(access::ShaderBindings)]
pub struct Compute {
    pub shader: DynamicShader,
    pub entry_point: String,
    pub pipeline_id: CachedComputePipelineId,
    pub bind_group_layout_descriptors: Vec<(u32, BindGroupLayoutDescriptor)>,
    /// The invocations one workgroup covers in each dimension.
    pub workgroup_size: [u32; 3],
    pub mesh_bindings: HashMap<String, MeshBindingRef>,
    /// Storage arrays bound to a particle system's columns by the last apply or emit.
    pub column_bindings: HashSet<String>,
}

fn queue_pipeline(
    In(descriptor): In<ComputePipelineDescriptor>,
    pipeline_cache: Res<PipelineCache>,
) -> CachedComputePipelineId {
    pipeline_cache.queue_compute_pipeline(descriptor)
}

fn pump_pipeline(
    In(id): In<CachedComputePipelineId>,
    mut pipeline_cache: ResMut<PipelineCache>,
) -> ProcessingResult<bool> {
    pipeline_cache.process_queue();
    match pipeline_cache.get_compute_pipeline_state(id) {
        CachedPipelineState::Ok(_) => Ok(true),
        CachedPipelineState::Err(e) => Err(ProcessingError::PipelineCompileError(format!("{e}"))),
        _ => Ok(false),
    }
}

/// The parameter values `reset` restores.
#[derive(Component)]
pub(crate) struct Defaults(DynamicShader);

pub(crate) fn keep_defaults(
    In(entity): In<Entity>,
    mut commands: Commands,
    computes: Query<&Compute>,
) -> ProcessingResult<()> {
    let compute = computes
        .get(entity)
        .map_err(|_| ProcessingError::ComputeNotFound)?;
    commands
        .entity(entity)
        .insert(Defaults(compute.shader.clone()));
    Ok(())
}

/// Restores the values kept as defaults; bound buffers and images stay as they are.
pub(crate) fn reset(
    In(entity): In<Entity>,
    mut computes: Query<(&mut Compute, &Defaults)>,
) -> ProcessingResult<()> {
    let (mut compute, Defaults(defaults)) = computes
        .get_mut(entity)
        .map_err(|_| ProcessingError::ComputeNotFound)?;
    for i in 0..defaults.field_len() {
        if let Some(name) = defaults.name_at(i)
            && let Some(value) = defaults.field_at(i)
            && let Some(field) = compute.shader.field_mut(name)
        {
            field.apply(value);
        }
    }
    Ok(())
}

pub fn create_compute(app: &mut App, shader_entity: Entity) -> ProcessingResult<Entity> {
    let (module, shader_handle) = {
        let program = app
            .world()
            .get::<Shader>(shader_entity)
            .ok_or(ProcessingError::ShaderNotFound)?;
        (program.module.clone(), program.shader_handle.clone())
    };

    let compute_ep = module
        .entry_points
        .iter()
        .find(|ep| ep.stage == naga::ShaderStage::Compute)
        .ok_or_else(|| {
            ProcessingError::ShaderCompilationError(
                "Shader has no @compute entry point".to_string(),
            )
        })?;
    let entry_point = compute_ep.name.clone();
    let workgroup_size = workgroup_size(&module, &entry_point)?;

    let mut shader = DynamicShader::new(module).map_err(|e| {
        let mut msg = e.to_string();
        let mut src: &dyn std::error::Error = &e;
        while let Some(s) = src.source() {
            msg.push_str(&format!("\n  caused by: {s}"));
            src = s;
        }
        ProcessingError::ShaderCompilationError(msg)
    })?;
    shader.init();

    let reflection = shader.reflection();
    let groups: BTreeSet<u32> = reflection.parameters().map(|p| p.group()).collect();

    let bind_group_layout_descriptors: Vec<(u32, BindGroupLayoutDescriptor)> = groups
        .iter()
        .map(|&group| {
            let entries = reflection.bind_group_layout(group);
            (
                group,
                BindGroupLayoutDescriptor {
                    label: "compute_bind_group_layout".into(),
                    entries,
                },
            )
        })
        .collect();

    let max_group = groups.iter().last().copied().map_or(0, |g| g + 1);
    let mut layout_descriptors = vec![BindGroupLayoutDescriptor::default(); max_group as usize];
    for (group, desc) in &bind_group_layout_descriptors {
        layout_descriptors[*group as usize] = desc.clone();
    }

    let descriptor = ComputePipelineDescriptor {
        label: Some("processing_compute".into()),
        layout: layout_descriptors,
        immediate_size: 0,
        shader: shader_handle.clone(),
        shader_defs: Vec::new(),
        entry_point: Some(entry_point.clone().into()),
        constants: Vec::new(),
        zero_initialize_workgroup_memory: true,
    };

    let pipeline_id = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(queue_pipeline, descriptor)
        .unwrap();

    const MAX_WAIT: u32 = 64;
    for _ in 0..MAX_WAIT {
        graphics::pump(app);
        let done = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .run_system_cached_with(pump_pipeline, pipeline_id)
            .unwrap()?;
        if done {
            return Ok(app
                .world_mut()
                .spawn(Compute {
                    shader,
                    entry_point,
                    pipeline_id,
                    bind_group_layout_descriptors,
                    workgroup_size,
                    mesh_bindings: HashMap::new(),
                    column_bindings: HashSet::new(),
                })
                .id());
        }
    }
    Err(ProcessingError::PipelineNotReady(MAX_WAIT))
}

/// The compute kept for `shader`, made on first use.
pub fn for_shader(app: &mut App, shader: Entity) -> ProcessingResult<Entity> {
    if let Some(&compute) = app
        .world()
        .resource::<ComputeRegistry>()
        .by_shader
        .get(&shader)
    {
        return Ok(compute);
    }
    let compute = create_compute(app, shader)?;
    app.world_mut()
        .resource_mut::<ComputeRegistry>()
        .by_shader
        .insert(shader, compute);
    Ok(compute)
}

/// The invocations one workgroup of a compute entry point covers, with any size given by an
/// override at the override's default.
pub fn workgroup_size(module: &naga::Module, entry_point: &str) -> ProcessingResult<[u32; 3]> {
    let find = |module: &naga::Module| {
        module
            .entry_points
            .iter()
            .find(|entry| entry.stage == naga::ShaderStage::Compute && entry.name == entry_point)
            .map(|entry| {
                (
                    entry.workgroup_size,
                    entry.workgroup_size_overrides.is_some(),
                )
            })
    };
    let invalid = |error: String| ProcessingError::ShaderCompilationError(error);
    let (size, overridden) =
        find(module).ok_or_else(|| invalid("Shader has no @compute entry point".to_string()))?;
    if !overridden {
        return Ok(size);
    }
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    .map_err(|error| invalid(error.to_string()))?;
    let (resolved, _) = naga::back::pipeline_constants::process_overrides(
        module,
        &info,
        Some((naga::ShaderStage::Compute, entry_point)),
        &Default::default(),
    )
    .map_err(|error| invalid(format!("workgroup size: {error}")))?;
    find(&resolved)
        .map(|(size, _)| size)
        .ok_or_else(|| invalid("Shader has no @compute entry point".to_string()))
}

/// The workgroups that cover `invocations`, or `None` when there are none to run.
pub fn workgroups(
    invocations: [u32; 3],
    size: [u32; 3],
    limit: u32,
) -> ProcessingResult<Option<[u32; 3]>> {
    if invocations.contains(&0) {
        return Ok(None);
    }
    let mut groups = [0; 3];
    for dimension in 0..3 {
        groups[dimension] = invocations[dimension].div_ceil(size[dimension].max(1));
        if groups[dimension] > limit {
            return Err(ProcessingError::InvalidArgument(format!(
                "{} invocations in workgroups of {} is {} workgroups, and one dispatch takes \
                 at most {limit} in a dimension",
                invocations[dimension], size[dimension], groups[dimension]
            )));
        }
    }
    Ok(Some(groups))
}

/// A kernel dispatch, with the shader's values as they were when it was issued.
#[derive(Clone)]
pub struct KernelDispatch {
    pub pipeline: CachedComputePipelineId,
    pub layouts: Vec<(u32, BindGroupLayoutDescriptor)>,
    pub shader: DynamicShader,
    pub mesh_bindings: Vec<(String, ResolvedMeshBinding)>,
    pub workgroups: [u32; 3],
}

/// Whether everything `shader` binds is available.
pub(crate) fn check_bindings(
    shader: &DynamicShader,
    has_buffer: impl Fn(&Handle<ShaderBuffer>) -> bool,
    has_image: impl Fn(&Handle<bevy::image::Image>) -> bool,
    bound_elsewhere: impl Fn(&str) -> bool,
) -> ProcessingResult<()> {
    for param in shader.reflection().parameters() {
        let Some(name) = param.name() else { continue };
        let bound = match (shader.buffer_handle(name), shader.image_handle(name)) {
            (Some(handle), _) => Some(has_buffer(handle)),
            (_, Some(handle)) => Some(has_image(handle)),
            _ => shader.texture_view(name).map(|_| true),
        };
        match bound {
            Some(true) => {}
            Some(false) => return Err(ProcessingError::ResourceNotReady(name.to_string())),
            None => {
                let what = match param.category() {
                    ParameterCategory::Storage { .. } => "storage array",
                    ParameterCategory::Texture => "texture",
                    ParameterCategory::StorageTexture { .. } => "storage texture",
                    _ => continue,
                };
                if !bound_elsewhere(name) {
                    return Err(ProcessingError::InvalidArgument(format!(
                        "nothing is bound to the shader's {what} `{name}`"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[derive(SystemParam)]
pub struct KernelParams<'w> {
    pipeline_cache: Res<'w, PipelineCache>,
    render_device: Res<'w, RenderDevice>,
    gpu_images: Res<'w, RenderAssets<GpuImage>>,
    gpu_buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
    render_meshes: Res<'w, RenderAssets<RenderMesh>>,
    mesh_allocator: Res<'w, MeshAllocator>,
}

impl KernelParams<'_> {
    /// Whether everything `kernel` binds is on the GPU.
    pub fn check(&self, kernel: &KernelDispatch) -> ProcessingResult<()> {
        self.pipeline_cache
            .get_compute_pipeline(kernel.pipeline)
            .ok_or(ProcessingError::PipelineNotReady(0))?;
        let shader = &kernel.shader;
        let reflection = shader.reflection();
        check_bindings(
            shader,
            |handle| self.gpu_buffers.get(handle).is_some(),
            |handle| self.gpu_images.get(handle).is_some(),
            |name| kernel.mesh_bindings.iter().any(|(n, _)| n == name),
        )?;
        for (name, resolved) in &kernel.mesh_bindings {
            if reflection.parameter(name).is_none() {
                return Err(ProcessingError::UnknownShaderProperty(name.clone()));
            }
            let mesh = match resolved {
                ResolvedMeshBinding::Attribute { mesh, .. }
                | ResolvedMeshBinding::Index { mesh } => mesh.id(),
            };
            if self.render_meshes.get(mesh).is_none() {
                return Err(ProcessingError::ResourceNotReady(name.clone()));
            }
            resolve_mesh_binding(resolved, &self.render_meshes, &self.mesh_allocator)?;
        }
        Ok(())
    }

    pub fn encode(
        &self,
        kernel: &KernelDispatch,
        encoder: &mut CommandEncoder,
    ) -> ProcessingResult<()> {
        let pipeline = self
            .pipeline_cache
            .get_compute_pipeline(kernel.pipeline)
            .ok_or(ProcessingError::PipelineNotReady(0))?;
        let shader = &kernel.shader;
        let reflection = shader.reflection();
        let mut bind_groups = Vec::new();
        for (group, desc) in &kernel.layouts {
            let layout = self.pipeline_cache.get_bind_group_layout(desc);
            let mut bindings = reflection.create_bindings(
                *group,
                shader,
                &self.render_device,
                &self.gpu_images,
                &self.gpu_buffers,
            );

            for (name, resolved) in &kernel.mesh_bindings {
                let Some(param) = reflection.parameter(name) else {
                    return Err(ProcessingError::UnknownShaderProperty(name.clone()));
                };
                if param.group() != *group {
                    continue;
                }
                let buffer =
                    resolve_mesh_binding(resolved, &self.render_meshes, &self.mesh_allocator)?;
                let binding_idx = param.binding();
                if let Some(slot) = bindings.iter_mut().find(|(b, _)| *b == binding_idx) {
                    slot.1 = OwnedBindingResource::Buffer(buffer);
                } else {
                    bindings.push((binding_idx, OwnedBindingResource::Buffer(buffer)));
                }
            }

            let bind_group_entries: Vec<_> = bindings
                .iter()
                .map(
                    |(binding, resource)| bevy::render::render_resource::BindGroupEntry {
                        binding: *binding,
                        resource: resource.get_binding(),
                    },
                )
                .collect();

            bind_groups.push(self.render_device.create_bind_group(
                Some("compute_bind_group"),
                &layout,
                &bind_group_entries,
            ));
        }

        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: Some("compute_pass"),
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        for ((group, _), bind_group) in kernel.layouts.iter().zip(bind_groups.iter()) {
            pass.set_bind_group(*group, bind_group, &[]);
        }
        let [x, y, z] = kernel.workgroups;
        pass.dispatch_workgroups(x, y, z);
        Ok(())
    }
}

pub fn check(InRef(kernel): InRef<KernelDispatch>, params: KernelParams) -> ProcessingResult<()> {
    params.check(kernel)
}

pub fn dispatch(
    In(kernel): In<KernelDispatch>,
    params: KernelParams,
    render_queue: Res<RenderQueue>,
) -> ProcessingResult<()> {
    params.check(&kernel)?;
    let mut encoder = params
        .render_device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    params.encode(&kernel, &mut encoder)?;
    render_queue.submit(std::iter::once(encoder.finish()));
    Ok(())
}

pub fn destroy_compute(
    In(entity): In<Entity>,
    mut commands: Commands,
    mut registry: ResMut<ComputeRegistry>,
) -> ProcessingResult<()> {
    registry
        .by_shader
        .retain(|_, &mut compute| compute != entity);
    commands.entity(entity).despawn();
    Ok(())
}

fn resolve_mesh_binding(
    resolved: &ResolvedMeshBinding,
    render_meshes: &RenderAssets<RenderMesh>,
    mesh_allocator: &MeshAllocator,
) -> ProcessingResult<bevy::render::render_resource::Buffer> {
    match resolved {
        ResolvedMeshBinding::Attribute { mesh, attribute } => {
            let mesh_id = &mesh.id();
            let render_mesh = render_meshes
                .get(*mesh_id)
                .ok_or(ProcessingError::GeometryNotFound)?;
            let binding_idx = render_mesh
                .layout
                .0
                .binding_index_for_attribute(attribute.id)
                .ok_or_else(|| {
                    ProcessingError::InvalidArgument(format!(
                        "mesh has no `{}` attribute (deinterleave required?)",
                        attribute.name
                    ))
                })?;
            let slice = mesh_allocator
                .mesh_vertex_slice(mesh_id, binding_idx as u8)
                .ok_or_else(|| {
                    ProcessingError::InvalidArgument(format!(
                        "mesh attribute `{}` not yet allocated",
                        attribute.name
                    ))
                })?;
            Ok(slice.buffer.clone())
        }
        ResolvedMeshBinding::Index { mesh } => {
            let mesh_id = &mesh.id();
            let slice = mesh_allocator.mesh_index_slice(mesh_id).ok_or_else(|| {
                ProcessingError::InvalidArgument(
                    "mesh has no index buffer or it is not yet allocated".to_string(),
                )
            })?;
            Ok(slice.buffer.clone())
        }
    }
}

pub fn resolve_mesh_bindings(
    world: &World,
    compute: &Compute,
) -> ProcessingResult<Vec<(String, ResolvedMeshBinding)>> {
    let mut out = Vec::with_capacity(compute.mesh_bindings.len());
    for (name, mesh_ref) in &compute.mesh_bindings {
        let resolved = match mesh_ref {
            MeshBindingRef::Attribute { geom, attribute } => {
                let g = world
                    .get::<Geometry>(*geom)
                    .ok_or(ProcessingError::GeometryNotFound)?;
                let a = world
                    .get::<Attribute>(*attribute)
                    .ok_or(ProcessingError::InvalidEntity)?;
                ResolvedMeshBinding::Attribute {
                    mesh: g.handle.clone(),
                    attribute: a.inner,
                }
            }
            MeshBindingRef::Index { geom } => {
                let g = world
                    .get::<Geometry>(*geom)
                    .ok_or(ProcessingError::GeometryNotFound)?;
                ResolvedMeshBinding::Index {
                    mesh: g.handle.clone(),
                }
            }
        };
        out.push((name.clone(), resolved));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floats(values: &[f32]) -> Vec<u8> {
        values.iter().flat_map(|f| f.to_le_bytes()).collect()
    }

    fn module(source: &str) -> naga::Module {
        naga::front::wgsl::parse_str(source).unwrap()
    }

    #[test]
    fn the_workgroup_size_is_read_from_the_shader() {
        let fixed = module("@compute @workgroup_size(8, 4) fn main() {}");
        assert_eq!(workgroup_size(&fixed, "main").unwrap(), [8, 4, 1]);

        let overridden = module(
            "override width: u32 = 16; override rows = 2;
            @compute @workgroup_size(width, rows * 3) fn main() {}",
        );
        assert_eq!(workgroup_size(&overridden, "main").unwrap(), [16, 6, 1]);

        let fragment = module("@fragment fn main() -> @location(0) vec4f { return vec4f(); }");
        assert!(workgroup_size(&fragment, "main").is_err());
    }

    #[test]
    fn invocations_round_up_to_whole_workgroups() {
        assert_eq!(
            workgroups([100, 1, 1], [64, 1, 1], 65535).unwrap(),
            Some([2, 1, 1])
        );
        assert_eq!(
            workgroups([64, 9, 1], [64, 8, 1], 65535).unwrap(),
            Some([1, 2, 1])
        );
        assert_eq!(workgroups([0, 1, 1], [64, 1, 1], 65535).unwrap(), None);
        assert_eq!(
            workgroups([65535, 1, 1], [1, 1, 1], 65535).unwrap(),
            Some([65535, 1, 1])
        );
        let error = workgroups([65536, 1, 1], [1, 1, 1], 65535).unwrap_err();
        assert!(error.to_string().contains("65536 workgroups"), "{error}");
    }

    #[test]
    fn three_components_take_four() {
        assert_eq!(ElementLayout::of(1).stride, 4);
        assert_eq!(ElementLayout::of(2).stride, 8);
        assert_eq!(ElementLayout::of(3).stride, 16);
        assert_eq!(ElementLayout::of(4).stride, 16);
    }

    #[test]
    fn padding_round_trips() {
        let layout = ElementLayout::of(3);
        let tight = floats(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        let stored = layout.pad(&tight);
        assert_eq!(stored, floats(&[1.0, 2.0, 3.0, 0.0, 4.0, 5.0, 6.0, 0.0]));
        assert_eq!(layout.unpad(&stored), tight);
    }

    #[test]
    fn unpadded_elements_are_stored_as_given() {
        let layout = ElementLayout::of(2);
        let tight = floats(&[1.0, 2.0, 3.0, 4.0]);
        assert_eq!(layout.pad(&tight), tight);
        assert_eq!(layout.stored_range(8, 8).unwrap(), (8, 8));
    }

    #[test]
    fn ranges_move_to_where_elements_are_stored() {
        let layout = ElementLayout::of(3);
        assert_eq!(layout.stored_range(24, 12).unwrap(), (32, 16));
        assert!(layout.stored_range(4, 12).is_err());
        assert!(layout.stored_range(12, 8).is_err());
    }
}
