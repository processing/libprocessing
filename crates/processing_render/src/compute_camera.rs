use bevy::{
    asset::RenderAssetUsages,
    camera::{
        CameraOutputMode, ClearColorConfig, ImageRenderTarget, RenderTarget,
        visibility::RenderLayers,
    },
    ecs::{entity::EntityHashMap, schedule::ScheduleLabel, system::SystemParam},
    math::URect,
    prelude::*,
    render::{
        RenderApp,
        camera::CameraRenderGraph,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{
            Buffer as WgpuBuffer, BufferInitDescriptor, BufferUsages, Extent3d, Origin3d,
            TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureFormat,
            TextureUsages,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
        view::Msaa,
    },
};

use crate::{access, compute, graphics, image};
use compute::KernelDispatch;

pub struct ComputeCameraPlugin;

impl Plugin for ComputeCameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ComputeCameras>()
            .init_resource::<PendingWrites>()
            .add_plugins(ExtractComponentPlugin::<QueuedCompute>::default())
            .add_systems(First, clear_unclaimed)
            .add_systems(Last, (stage_pending, reset_camera_pool).chain());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_schedule(Schedule::new(ComputeGraph))
                .add_systems(ComputeGraph, run_compute);
        }
    }
}

/// The schedule of a camera that runs GPU work other than drawing.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash, Default)]
pub(crate) struct ComputeGraph;

#[derive(Clone)]
pub(crate) enum ComputeWork {
    Kernel(Box<KernelDispatch>),
    CopyBuffer {
        staging: WgpuBuffer,
        target: Handle<ShaderBuffer>,
        /// Staging offset, buffer offset, size.
        copies: Vec<(u64, u64, u64)>,
    },
    CopyTexture {
        staging: WgpuBuffer,
        bytes_per_row: u32,
        target: Handle<bevy::image::Image>,
        rect: URect,
    },
    /// A sampling copy between images, which may differ in size and format.
    Blit {
        source: Handle<bevy::image::Image>,
        target: Handle<bevy::image::Image>,
    },
    ImageFilter {
        target: Handle<bevy::image::Image>,
        pass: Box<crate::render::filter::FilterPass>,
    },
}

/// The work a compute camera runs, in the order it was issued.
#[derive(Component, Clone, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct QueuedCompute(Vec<ComputeWork>);

#[derive(Resource, Default)]
struct ComputeCameras {
    pool: Vec<Entity>,
    used: usize,
    /// The camera taking work, and the queue order it was given.
    open: Option<(Entity, isize)>,
    target: Option<Handle<Image>>,
}

fn target(world: &mut World) -> Handle<Image> {
    if let Some(target) = &world.resource::<ComputeCameras>().target {
        return target.clone();
    }
    let mut image = Image::new_target_texture(1, 1, TextureFormat::Rgba8Unorm, None);
    image.asset_usage = RenderAssetUsages::RENDER_WORLD;
    image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    let handle = world.resource_mut::<Assets<Image>>().add(image);
    world.resource_mut::<ComputeCameras>().target = Some(handle.clone());
    handle
}

/// The compute camera that runs after everything queued so far.
fn camera(world: &mut World) -> Entity {
    let order = world.resource::<graphics::QueueOrder>().current();
    if let Some((camera, opened)) = world.resource::<ComputeCameras>().open
        && opened == order
    {
        return camera;
    }
    let target = target(world);
    let cameras = world.resource::<ComputeCameras>();
    let camera = match cameras.pool.get(cameras.used) {
        Some(&camera) => camera,
        None => {
            let camera = world
                .spawn((
                    Camera {
                        clear_color: ClearColorConfig::None,
                        output_mode: CameraOutputMode::Skip,
                        ..default()
                    },
                    CameraRenderGraph::new(ComputeGraph),
                    RenderTarget::Image(ImageRenderTarget::from(target)),
                    RenderLayers::none(),
                    Msaa::Off,
                ))
                .id();
            world.resource_mut::<ComputeCameras>().pool.push(camera);
            camera
        }
    };
    let order = graphics::enqueue_camera(world, camera);
    world.entity_mut(camera).insert(QueuedCompute::default());
    let mut cameras = world.resource_mut::<ComputeCameras>();
    cameras.used += 1;
    cameras.open = Some((camera, order));
    camera
}

fn queue(world: &mut World, work: ComputeWork, access: &access::AccessSet) {
    let camera = camera(world);
    seal(world);
    if let Some(mut queued) = world.get_mut::<QueuedCompute>(camera) {
        queued.0.push(work);
    }
    world.resource_mut::<access::QueuedAccess>().record(access);
}

pub(crate) fn queue_work(app: &mut App, work: ComputeWork, access: &access::AccessSet) {
    queue(app.world_mut(), work, access);
}

pub fn queue_kernel(app: &mut App, kernel: KernelDispatch, access: &access::AccessSet) {
    queue(
        app.world_mut(),
        ComputeWork::Kernel(Box::new(kernel)),
        access,
    );
}

enum OpenWrite {
    /// Bytes of the buffer's CPU copy.
    Mirrored {
        target: Handle<ShaderBuffer>,
        start: u64,
        end: u64,
    },
    /// Writes to a buffer whose CPU copy is stale.
    Chunks {
        target: Handle<ShaderBuffer>,
        chunks: Vec<(u64, Vec<u8>)>,
    },
    /// A rect of the image's CPU copy.
    Image {
        target: Handle<bevy::image::Image>,
        rect: URect,
    },
}

/// CPU writes at the tail of the queue, one per target, in the order they opened.
#[derive(Resource, Default)]
struct PendingWrites {
    camera: Option<Entity>,
    writes: EntityHashMap<OpenWrite>,
    order: Vec<Entity>,
}

pub(crate) fn seal(world: &mut World) {
    if !world.resource::<PendingWrites>().order.is_empty() {
        world.run_system_cached(stage_pending).unwrap();
    }
}

impl OpenWrite {
    /// Merges a compatible write, or returns the incoming one.
    fn join(&mut self, write: OpenWrite) -> Result<(), OpenWrite> {
        match (self, write) {
            (
                OpenWrite::Mirrored { start, end, .. },
                OpenWrite::Mirrored {
                    start: other_start,
                    end: other_end,
                    ..
                },
            ) => {
                *start = (*start).min(other_start);
                *end = (*end).max(other_end);
                Ok(())
            }
            (OpenWrite::Chunks { chunks, .. }, OpenWrite::Chunks { chunks: more, .. }) => {
                chunks.extend(more);
                Ok(())
            }
            (OpenWrite::Image { rect, .. }, OpenWrite::Image { rect: more, .. }) => {
                *rect = rect.union(more);
                Ok(())
            }
            (_, write) => Err(write),
        }
    }
}

fn pending_write(world: &mut World, entity: Entity, write: OpenWrite) {
    let camera = camera(world);
    let mut pending = world.resource_mut::<PendingWrites>();
    debug_assert!(pending.order.is_empty() || pending.camera == Some(camera));
    pending.camera = Some(camera);
    let write = match pending.writes.get_mut(&entity) {
        Some(open) => match open.join(write) {
            Ok(()) => return,
            Err(write) => {
                world.run_system_cached_with(stage, entity).unwrap();
                write
            }
        },
        None => {
            let access = access::AccessSet::writing(world, entity);
            world
                .resource_mut::<access::QueuedAccess>()
                .record_copy(&access);
            write
        }
    };
    let mut pending = world.resource_mut::<PendingWrites>();
    pending.writes.insert(entity, write);
    pending.order.push(entity);
}

pub fn queue_buffer_write(
    app: &mut App,
    entity: Entity,
    target: Handle<ShaderBuffer>,
    offset: u64,
    data: Vec<u8>,
    mirrored: bool,
) {
    let write = if mirrored {
        OpenWrite::Mirrored {
            target,
            start: offset,
            end: offset + data.len() as u64,
        }
    } else {
        OpenWrite::Chunks {
            target,
            chunks: vec![(offset, data)],
        }
    };
    pending_write(app.world_mut(), entity, write);
}

pub fn queue_image_write(
    app: &mut App,
    entity: Entity,
    target: Handle<bevy::image::Image>,
    rect: URect,
) {
    pending_write(app.world_mut(), entity, OpenWrite::Image { target, rect });
}

/// Staging resources for pending CPU copies.
#[derive(SystemParam)]
struct Staging<'w, 's> {
    pending: ResMut<'w, PendingWrites>,
    buffers: Res<'w, Assets<ShaderBuffer>>,
    images: Res<'w, Assets<bevy::image::Image>>,
    device: Res<'w, RenderDevice>,
    queued: Query<'w, 's, &'static mut QueuedCompute>,
}

impl Staging<'_, '_> {
    fn stage(&mut self, entity: Entity) {
        let Some(write) = self.pending.writes.remove(&entity) else {
            return;
        };
        self.pending.order.retain(|&pending| pending != entity);
        let Some(camera) = self.pending.camera else {
            return;
        };
        let work = match self.staged(write) {
            Ok(work) => work,
            Err(error) => {
                warn!("CPU write dropped: {error}");
                return;
            }
        };
        if let Ok(mut queued) = self.queued.get_mut(camera) {
            queued.0.push(work);
        }
    }

    fn buffer(&self, contents: &[u8]) -> WgpuBuffer {
        self.device.create_buffer_with_data(&BufferInitDescriptor {
            label: Some("compute_camera_staging"),
            contents,
            usage: BufferUsages::COPY_SRC,
        })
    }

    fn staged(&self, write: OpenWrite) -> processing_core::error::Result<ComputeWork> {
        use processing_core::error::ProcessingError;
        Ok(match write {
            OpenWrite::Mirrored { target, start, end } => {
                let asset = self
                    .buffers
                    .get(&target)
                    .ok_or(ProcessingError::BufferNotFound)?;
                let bytes =
                    compute::shader_buffer_bytes(asset).ok_or(ProcessingError::BufferNotFound)?;
                ComputeWork::CopyBuffer {
                    staging: self.buffer(&bytes[start as usize..end as usize]),
                    target,
                    copies: vec![(0, start, end - start)],
                }
            }
            OpenWrite::Chunks { target, chunks } => {
                let mut contents = Vec::new();
                let mut copies = Vec::with_capacity(chunks.len());
                for (offset, data) in chunks {
                    copies.push((contents.len() as u64, offset, data.len() as u64));
                    contents.extend_from_slice(&data);
                }
                ComputeWork::CopyBuffer {
                    staging: self.buffer(&contents),
                    target,
                    copies,
                }
            }
            OpenWrite::Image { target, rect } => {
                let image = self
                    .images
                    .get(&target)
                    .ok_or(ProcessingError::ImageNotFound)?;
                let data = image
                    .data
                    .as_deref()
                    .ok_or(ProcessingError::ImageNotFound)?;
                let px_size = image::pixel_size(image.texture_descriptor.format)?;
                let stride = image.texture_descriptor.size.width as usize * px_size;
                let row = rect.width() as usize * px_size;
                let bytes_per_row = RenderDevice::align_copy_bytes_per_row(row);
                let mut contents = vec![0u8; bytes_per_row * rect.height() as usize];
                for y in 0..rect.height() as usize {
                    let src = (rect.min.y as usize + y) * stride + rect.min.x as usize * px_size;
                    contents[y * bytes_per_row..y * bytes_per_row + row]
                        .copy_from_slice(&data[src..src + row]);
                }
                ComputeWork::CopyTexture {
                    staging: self.buffer(&contents),
                    bytes_per_row: bytes_per_row as u32,
                    target,
                    rect,
                }
            }
        })
    }
}

fn stage(In(entity): In<Entity>, mut staging: Staging) {
    staging.stage(entity);
}

fn stage_pending(mut staging: Staging) {
    for entity in std::mem::take(&mut staging.pending.order) {
        staging.stage(entity);
    }
}

fn reset_camera_pool(mut cameras: ResMut<ComputeCameras>) {
    cameras.used = 0;
    cameras.open = None;
}

/// Drops the work of cameras that ran last update and haven't been reused.
fn clear_unclaimed(cameras: Res<ComputeCameras>, mut queued: Query<&mut QueuedCompute>) {
    for &camera in &cameras.pool[cameras.used..] {
        if let Ok(mut work) = queued.get_mut(camera)
            && !work.0.is_empty()
        {
            work.0.clear();
        }
    }
}

fn run_compute(
    view: ViewQuery<&QueuedCompute>,
    params: compute::KernelParams,
    image_pass: crate::render::filter::ImagePass,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    render_device: Res<RenderDevice>,
    mut blitter: ResMut<image::BlitterCache>,
    mut render_context: RenderContext,
) {
    let QueuedCompute(work) = view.into_inner();
    if work.is_empty() {
        return;
    }
    let encoder = render_context.command_encoder();
    for work in work {
        match work {
            ComputeWork::Kernel(kernel) => {
                if let Err(error) = params.encode(kernel, encoder) {
                    warn!("compute kernel failed: {error}");
                }
            }
            ComputeWork::CopyBuffer {
                staging,
                target,
                copies,
            } => {
                let Some(gpu_buffer) = gpu_buffers.get(target) else {
                    warn!("buffer write dropped: the buffer is not on the GPU");
                    continue;
                };
                for &(from, to, size) in copies {
                    encoder.copy_buffer_to_buffer(staging, from, &gpu_buffer.buffer, to, size);
                }
            }
            ComputeWork::CopyTexture {
                staging,
                bytes_per_row,
                target,
                rect,
            } => {
                let Some(gpu_image) = gpu_images.get(target) else {
                    warn!("image write dropped: the image is not on the GPU");
                    continue;
                };
                encoder.copy_buffer_to_texture(
                    TexelCopyBufferInfo {
                        buffer: staging,
                        layout: TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(*bytes_per_row),
                            rows_per_image: None,
                        },
                    },
                    TexelCopyTextureInfo {
                        texture: &gpu_image.texture,
                        mip_level: 0,
                        origin: Origin3d {
                            x: rect.min.x,
                            y: rect.min.y,
                            z: 0,
                        },
                        aspect: Default::default(),
                    },
                    Extent3d {
                        width: rect.width(),
                        height: rect.height(),
                        depth_or_array_layers: 1,
                    },
                );
            }
            ComputeWork::Blit { source, target } => {
                let (Some(source), Some(target)) = (gpu_images.get(source), gpu_images.get(target))
                else {
                    warn!("image copy dropped: an image is not on the GPU");
                    continue;
                };
                blitter.copy(
                    render_device.wgpu_device(),
                    encoder,
                    &source.texture_view,
                    &target.texture_view,
                    target.texture_descriptor.format,
                    image::sample_filter(&render_device, source.texture_descriptor.format),
                    false,
                );
            }
            ComputeWork::ImageFilter { target, pass } => {
                let Some(target) = gpu_images.get(target) else {
                    warn!("image filter dropped: the image is not on the GPU");
                    continue;
                };
                if let Err(error) = image_pass.encode(&target.texture, (**pass).clone(), encoder) {
                    warn!("image filter failed: {error}");
                }
            }
        }
    }
}
