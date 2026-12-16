use std::collections::{BTreeSet, HashMap};

use bevy::{
    core_pipeline::FullscreenShader,
    ecs::schedule::ScheduleLabel,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{
            BindGroupEntry, BindGroupLayoutDescriptor, CachedPipelineState, CachedRenderPipelineId,
            ColorTargetState, ColorWrites, CommandEncoder, CommandEncoderDescriptor, FragmentState,
            LoadOp, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor,
            RenderPipelineDescriptor, Sampler, SamplerDescriptor, StoreOp, Texture,
            TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
            TextureViewDescriptor,
        },
        renderer::{RenderContext, ViewQuery},
        renderer::{RenderDevice, RenderQueue},
        storage::{GpuShaderBuffer, ShaderBuffer},
        texture::GpuImage,
        view::ViewTarget,
    },
    shader::Shader as ShaderAsset,
};
use bevy_naga_reflect::{dynamic_shader::DynamicShader, reflect::ParameterCategory};

use crate::material::custom::{Shader, apply_reflect_field, find_param_containing_field};
use crate::{access, compute, compute_camera, graphics, image};
use graphics::{GraphicsView, find_view_target};
use processing_core::error::{ProcessingError, Result as ProcessingResult};

const F_RESOLUTION: &str = "resolution";
const F_TEXEL_SIZE: &str = "texel_size";
const F_PASS_INDEX: &str = "pass_index";
const F_PASS_COUNT: &str = "pass_count";

pub mod builtin {
    pub const INVERT: &str = include_str!("filters/invert.wgsl");
    pub const GRAY: &str = include_str!("filters/gray.wgsl");
    pub const THRESHOLD: &str = include_str!("filters/threshold.wgsl");
    pub const POSTERIZE: &str = include_str!("filters/posterize.wgsl");
    pub const OPAQUE: &str = include_str!("filters/opaque.wgsl");
    pub const ERODE: &str = include_str!("filters/erode.wgsl");
    pub const DILATE: &str = include_str!("filters/dilate.wgsl");
    pub const BLUR: &str = include_str!("filters/blur.wgsl");
    pub const COMPOSITE: &str = include_str!("filters/composite.wgsl");
    pub const FEEDBACK: &str = include_str!("filters/feedback.wgsl");
    pub const COPY_REGION: &str = include_str!("filters/copy_region.wgsl");
}

/// Values of the `THRESHOLD` filter's `channel`, `compare` and `alpha` parameters.
pub mod threshold {
    pub const CHANNEL_MAX: u32 = 0;
    pub const CHANNEL_LUMINANCE: u32 = 1;
    pub const CHANNEL_RED: u32 = 2;
    pub const CHANNEL_GREEN: u32 = 3;
    pub const CHANNEL_BLUE: u32 = 4;
    pub const CHANNEL_ALPHA: u32 = 5;
    pub const CHANNEL_MEAN: u32 = 6;

    pub const COMPARE_GEQ: u32 = 0;
    pub const COMPARE_GREATER: u32 = 1;
    pub const COMPARE_LEQ: u32 = 2;
    pub const COMPARE_LESS: u32 = 3;
    pub const COMPARE_EQ: u32 = 4;
    pub const COMPARE_NEQ: u32 = 5;

    pub const ALPHA_KEEP: u32 = 0;
    pub const ALPHA_SAME: u32 = 1;
    pub const ALPHA_ONE: u32 = 2;
}

#[derive(Component)]
#[require(access::ShaderBindings)]
pub struct Filter {
    pub shader: DynamicShader,
    pub entry_point: String,
    pub handle: Handle<ShaderAsset>,
    pub layouts: Vec<(u32, BindGroupLayoutDescriptor)>,
    pub passes: u32,
    pub pipelines: HashMap<TextureFormat, CachedRenderPipelineId>,
}

#[derive(Resource)]
pub(crate) struct FilterSampler(Sampler);

#[derive(Resource, Default)]
pub struct FilterRegistry {
    /// User filters, keyed by the shader entity they wrap.
    pub(crate) by_shader: HashMap<Entity, Entity>,
    /// Built-in filters, keyed by their shader source.
    pub(crate) builtins: HashMap<&'static str, Entity>,
}

pub struct FilterPlugin;

impl Plugin for FilterPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FilterRegistry>()
            .add_plugins(ExtractComponentPlugin::<QueuedFilter>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .add_schedule(Schedule::new(FilterGraph))
                .add_systems(RenderStartup, init_filter_sampler)
                .add_systems(FilterGraph, filter_segment);
        }
    }
}

fn init_filter_sampler(mut commands: Commands, render_device: Res<RenderDevice>) {
    let sampler = render_device.create_sampler(&SamplerDescriptor::default());
    commands.insert_resource(FilterSampler(sampler));
}

pub fn create(app: &mut App, shader_entity: Entity) -> ProcessingResult<Entity> {
    if let Some(&filter) = app
        .world()
        .resource::<FilterRegistry>()
        .by_shader
        .get(&shader_entity)
    {
        return Ok(filter);
    }

    let (module, handle) = {
        let program = app
            .world()
            .get::<Shader>(shader_entity)
            .ok_or(ProcessingError::ShaderNotFound)?;
        (program.module.clone(), program.shader_handle.clone())
    };

    let entry_point = module
        .entry_points
        .iter()
        .find(|e| e.stage == naga::ShaderStage::Fragment)
        .map(|e| e.name.clone())
        .ok_or_else(|| {
            ProcessingError::ShaderCompilationError("filter shader has no fragment entry".into())
        })?;

    let mut shader = DynamicShader::new(module)
        .map_err(|e| ProcessingError::ShaderCompilationError(e.to_string()))?;
    shader.init();
    check_engine_slots(&shader)?;
    let layouts = reflected_layouts(&shader);

    let filter = app
        .world_mut()
        .spawn(Filter {
            shader,
            entry_point,
            handle,
            layouts,
            passes: 1,
            pipelines: HashMap::new(),
        })
        .id();
    app.world_mut()
        .resource_mut::<FilterRegistry>()
        .by_shader
        .insert(shader_entity, filter);
    Ok(filter)
}

pub fn set_passes(
    In((entity, passes)): In<(Entity, u32)>,
    mut filters: Query<&mut Filter>,
) -> ProcessingResult<()> {
    let mut filter = filters
        .get_mut(entity)
        .map_err(|_| ProcessingError::FilterNotFound)?;
    filter.passes = passes.max(1);
    Ok(())
}

/// The schedule of a camera that runs a filter over its graphics' canvas.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct FilterGraph;

/// The filter a segment camera runs, with its values as they were when it was applied.
#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct QueuedFilter(pub(crate) FilterPass);

/// What a filter needs from its `Filter` component to run
#[derive(Clone)]
pub(crate) struct FilterPass {
    shader: DynamicShader,
    layouts: Vec<(u32, BindGroupLayoutDescriptor)>,
    pipeline_id: CachedRenderPipelineId,
    size: UVec2,
    passes: u32,
}

/// The filter's pipeline for a target of `format`, compiled and ready
fn prepare(
    app: &mut App,
    filter: Entity,
    format: TextureFormat,
    size: UVec2,
) -> ProcessingResult<FilterPass> {
    let (shader, handle, entry, layouts, passes, cached) = {
        let f = app
            .world()
            .get::<Filter>(filter)
            .ok_or(ProcessingError::FilterNotFound)?;
        (
            f.shader.clone(),
            f.handle.clone(),
            f.entry_point.clone(),
            f.layouts.clone(),
            f.passes,
            f.pipelines.get(&format).copied(),
        )
    };

    let pipeline_id = match cached {
        Some(id) => id,
        None => {
            let id = app
                .sub_app_mut(RenderApp)
                .world_mut()
                .run_system_cached_with(queue_pipeline, (handle, entry, layouts.clone(), format))
                .unwrap();
            if let Some(mut f) = app.world_mut().get_mut::<Filter>(filter) {
                f.pipelines.insert(format, id);
            }
            id
        }
    };

    const MAX_WAIT: u32 = 64;
    let mut ready = false;
    for _ in 0..MAX_WAIT {
        ready = app
            .sub_app_mut(RenderApp)
            .world_mut()
            .run_system_cached_with(pump_pipeline, pipeline_id)
            .unwrap()?;
        if ready {
            break;
        }
    }
    if !ready {
        return Err(ProcessingError::PipelineNotReady(MAX_WAIT));
    }

    Ok(FilterPass {
        shader,
        layouts,
        pipeline_id,
        size,
        passes,
    })
}

/// Queues a filter over everything drawn to `graphics` so far, rendered in order with its passes.
pub fn apply(app: &mut App, graphics: Entity, filter: Entity) -> ProcessingResult<()> {
    graphics::close(app, graphics)?;
    graphics::invalidate_pixels(app, graphics);

    // The pipeline must target the view target's actual texture format, which
    // bevy may transform from the requested format (HDR, sRGB compositing).
    let target = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(target_info, graphics)
        .unwrap();
    let (format, size) = match target {
        Ok(target) => target,
        Err(_) => {
            graphics::pump(app);
            app.sub_app_mut(RenderApp)
                .world_mut()
                .run_system_cached_with(target_info, graphics)
                .unwrap()?
        }
    };

    let compiled = app
        .world()
        .get::<Filter>(filter)
        .ok_or(ProcessingError::FilterNotFound)?
        .pipelines
        .contains_key(&format);
    if !compiled || !bindings_ready(app, filter)? {
        graphics::pump(app);
        if !bindings_ready(app, filter)? {
            return Err(ProcessingError::ResourceNotReady("filter binding".into()));
        }
    }
    let mut access = access::AccessSet::using(app.world(), filter);
    graphics::publish_read(app, Some(graphics), &access)?;
    access::close_dependencies(app, &access)?;
    let pass = prepare(app, filter, format, size)?;
    access.canvas(graphics);
    graphics::queue_filter(app, graphics, QueuedFilter(pass), &access)
}

/// Runs a filter over an image's own pixels
pub fn apply_to_image(app: &mut App, image: Entity, filter: Entity) -> ProcessingResult<()> {
    let (handle, format, size) = {
        let p_image = app
            .world()
            .get::<image::Image>(image)
            .ok_or(ProcessingError::ImageNotFound)?;
        (
            p_image.handle.clone(),
            p_image.texture_format,
            UVec2::new(p_image.size.width, p_image.size.height),
        )
    };
    let mut access = access::AccessSet::using(app.world(), filter);
    graphics::publish_read(app, None, &access)?;
    let filter_writes: Vec<access::ResourceId> = access.written().collect();
    access.write(app.world(), image);
    let ready = image_filter_ready(app, filter, &handle, format)?;
    if access::plan(app, &access, ready)? == access::Plan::Ordered {
        image::sync_gpu(app, image)?;
        let pass = prepare(app, filter, format, size)?;
        compute_camera::queue_work(
            app,
            compute_camera::ComputeWork::ImageFilter {
                target: handle,
                pass: Box::new(pass),
            },
            &access,
        );
        return image::gpu_wrote(app, image);
    }
    run_image_filter(app, image, filter, size, filter_writes)
}

/// Whether the image, the filter's pipeline for `format` and its bindings are on the GPU.
fn image_filter_ready(
    app: &App,
    filter: Entity,
    handle: &Handle<bevy::image::Image>,
    format: TextureFormat,
) -> ProcessingResult<bool> {
    Ok(app
        .sub_app(RenderApp)
        .world()
        .resource::<RenderAssets<GpuImage>>()
        .get(handle)
        .is_some()
        && app
            .world()
            .get::<Filter>(filter)
            .is_some_and(|f| f.pipelines.contains_key(&format))
        && bindings_ready(app, filter)?)
}

fn run_image_filter(
    app: &mut App,
    image: Entity,
    filter: Entity,
    size: UVec2,
    filter_writes: Vec<access::ResourceId>,
) -> ProcessingResult<()> {
    graphics::pump(app);
    if !bindings_ready(app, filter)? {
        return Err(ProcessingError::ResourceNotReady("filter binding".into()));
    }
    image::flush_uploads(app)?;
    let texture = image::texture_for_write(app, image)?;
    let pass = prepare(app, filter, texture.format(), size)?;
    app.sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(run_image_pass, (texture, pass))
        .unwrap()?;
    app.world_mut()
        .run_system_cached_with(compute::invalidate, filter_writes)
        .unwrap();
    Ok(())
}

/// Whether everything the filter binds is on the GPU or will be next update.
fn bindings_ready(app: &App, filter: Entity) -> ProcessingResult<bool> {
    let f = app
        .world()
        .get::<Filter>(filter)
        .ok_or(ProcessingError::FilterNotFound)?;
    let world = app.world();
    let render_world = app.sub_app(RenderApp).world();
    let gpu_buffers = render_world.resource::<RenderAssets<GpuShaderBuffer>>();
    let gpu_images = render_world.resource::<RenderAssets<GpuImage>>();
    match compute::check_bindings(
        &f.shader,
        |handle| {
            gpu_buffers.get(handle).is_some()
                || world.resource::<Assets<ShaderBuffer>>().contains(handle)
        },
        |handle| {
            gpu_images.get(handle).is_some()
                || world
                    .resource::<Assets<bevy::image::Image>>()
                    .contains(handle)
        },
        |name| engine_input(&f.shader, name),
    ) {
        Ok(()) => Ok(true),
        Err(ProcessingError::ResourceNotReady(_)) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Whether `name` is the source texture the engine binds for each pass.
fn engine_input(shader: &DynamicShader, name: &str) -> bool {
    shader
        .reflection()
        .parameter(name)
        .is_some_and(|param| (param.group(), param.binding()) == INPUT_TEXTURE)
}

/// Where `processing::filter` declares the source texture, its sampler and the filter uniform.
const INPUT_TEXTURE: (u32, u32) = (0, 0);
const INPUT_SAMPLER: (u32, u32) = (0, 1);
const FILTER_UNIFORM: (u32, u32) = (0, 2);

/// Errors if the shader declares something other than the engine's own binding in its slots.
fn check_engine_slots(shader: &DynamicShader) -> ProcessingResult<()> {
    for param in shader.reflection().parameters() {
        let slot = (param.group(), param.binding());
        let (expected, what) = match slot {
            INPUT_TEXTURE => (ParameterCategory::Texture, "the source texture"),
            INPUT_SAMPLER => (ParameterCategory::Sampler, "the source sampler"),
            FILTER_UNIFORM => (ParameterCategory::Uniform, "the filter uniform"),
            _ => continue,
        };
        if param.category() != expected {
            return Err(ProcessingError::ShaderCompilationError(format!(
                "group {} binding {} is reserved for {what}",
                slot.0, slot.1
            )));
        }
    }
    Ok(())
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    mut registry: ResMut<FilterRegistry>,
) -> ProcessingResult<()> {
    registry.by_shader.retain(|_, &mut f| f != entity);
    registry.builtins.retain(|_, &mut f| f != entity);
    commands.entity(entity).despawn();
    Ok(())
}

fn reflected_layouts(shader: &DynamicShader) -> Vec<(u32, BindGroupLayoutDescriptor)> {
    let reflection = shader.reflection();
    let groups: BTreeSet<u32> = reflection.parameters().map(|p| p.group()).collect();
    groups
        .into_iter()
        .map(|group| {
            (
                group,
                BindGroupLayoutDescriptor {
                    label: "processing_filter_layout".into(),
                    entries: reflection.bind_group_layout(group),
                },
            )
        })
        .collect()
}

fn target_info(
    In(entity): In<Entity>,
    targets: Query<(&GraphicsView, &ViewTarget)>,
) -> ProcessingResult<(TextureFormat, UVec2)> {
    let vt = find_view_target(targets.iter(), entity).ok_or(ProcessingError::GraphicsNotFound)?;
    let size = vt.main_texture().size();
    Ok((
        vt.main_texture_format(),
        UVec2::new(size.width, size.height),
    ))
}

fn queue_pipeline(
    In((handle, entry, layouts, format)): In<(
        Handle<ShaderAsset>,
        String,
        Vec<(u32, BindGroupLayoutDescriptor)>,
        TextureFormat,
    )>,
    pipeline_cache: Res<PipelineCache>,
    fullscreen: Res<FullscreenShader>,
) -> CachedRenderPipelineId {
    let max_group = layouts.iter().map(|(g, _)| *g).max().map_or(0, |g| g + 1);
    let mut layout = vec![BindGroupLayoutDescriptor::default(); max_group as usize];
    for (group, desc) in &layouts {
        layout[*group as usize] = desc.clone();
    }

    let descriptor = RenderPipelineDescriptor {
        label: Some("processing_filter_pipeline".into()),
        layout,
        vertex: fullscreen.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: handle,
            entry_point: Some(entry.into()),
            targets: vec![Some(ColorTargetState {
                format,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    };
    pipeline_cache.queue_render_pipeline(descriptor)
}

fn pump_pipeline(
    In(id): In<CachedRenderPipelineId>,
    mut pipeline_cache: ResMut<PipelineCache>,
) -> ProcessingResult<bool> {
    pipeline_cache.process_queue();
    match pipeline_cache.get_render_pipeline_state(id) {
        CachedPipelineState::Ok(_) => Ok(true),
        CachedPipelineState::Err(e) => Err(ProcessingError::PipelineCompileError(format!("{e}"))),
        _ => Ok(false),
    }
}

#[allow(clippy::too_many_arguments)]
fn filter_segment(
    view: ViewQuery<(&ViewTarget, &QueuedFilter)>,
    pipeline_cache: Res<PipelineCache>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    filter_sampler: Res<FilterSampler>,
    mut render_context: RenderContext,
) {
    let (view_target, QueuedFilter(pass)) = view.into_inner();
    let mut pass = pass.clone();
    let render_device = render_context.render_device().clone();
    let context = PassContext {
        pipeline_cache: &pipeline_cache,
        render_device: &render_device,
        gpu_images: &gpu_images,
        gpu_buffers: &gpu_buffers,
        sampler: &filter_sampler.0,
    };
    let inputs = match context.begin(&mut pass) {
        Ok(inputs) => inputs,
        Err(error) => {
            warn!("filter skipped: {error}");
            return;
        }
    };
    let encoder = render_context.command_encoder();
    for index in 0..pass.passes {
        let post_process = view_target.post_process_write();
        if let Err(error) = context.draw(
            encoder,
            &mut pass,
            &inputs,
            index,
            post_process.source,
            post_process.destination,
        ) {
            warn!("filter pass failed: {error}");
            return;
        }
    }
}

/// Each pass draws into a scratch texture, which is then copied over the image
fn run_image_pass(
    In((texture, pass)): In<(Texture, FilterPass)>,
    image_pass: ImagePass,
    render_queue: Res<RenderQueue>,
) -> ProcessingResult<()> {
    let mut encoder = image_pass
        .render_device
        .create_command_encoder(&CommandEncoderDescriptor::default());
    image_pass.encode(&texture, pass, &mut encoder)?;
    render_queue.submit(std::iter::once(encoder.finish()));
    Ok(())
}

/// Runs a filter over an image's own pixels.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct ImagePass<'w> {
    pipeline_cache: Res<'w, PipelineCache>,
    render_device: Res<'w, RenderDevice>,
    gpu_images: Res<'w, RenderAssets<GpuImage>>,
    gpu_buffers: Res<'w, RenderAssets<GpuShaderBuffer>>,
    filter_sampler: Res<'w, FilterSampler>,
}

impl ImagePass<'_> {
    pub(crate) fn encode(
        &self,
        texture: &Texture,
        mut pass: FilterPass,
        encoder: &mut CommandEncoder,
    ) -> ProcessingResult<()> {
        let extent = texture.size();
        let scratch = self.render_device.create_texture(&TextureDescriptor {
            label: Some("processing_filter_scratch"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: texture.format(),
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let source = texture.create_view(&TextureViewDescriptor::default());
        let destination = scratch.create_view(&TextureViewDescriptor::default());
        let context = PassContext {
            pipeline_cache: &self.pipeline_cache,
            render_device: &self.render_device,
            gpu_images: &self.gpu_images,
            gpu_buffers: &self.gpu_buffers,
            sampler: &self.filter_sampler.0,
        };
        let inputs = context.begin(&mut pass)?;
        for index in 0..pass.passes {
            context.draw(encoder, &mut pass, &inputs, index, &source, &destination)?;
            encoder.copy_texture_to_texture(
                scratch.as_image_copy(),
                texture.as_image_copy(),
                extent,
            );
        }
        Ok(())
    }
}

struct PassContext<'a> {
    pipeline_cache: &'a PipelineCache,
    render_device: &'a RenderDevice,
    gpu_images: &'a RenderAssets<GpuImage>,
    gpu_buffers: &'a RenderAssets<GpuShaderBuffer>,
    sampler: &'a Sampler,
}

/// The reflected names of the engine's input texture and sampler
struct PassInputs {
    texture: Option<String>,
    sampler: Option<String>,
    has_pass_index: bool,
}

impl PassContext<'_> {
    fn begin(&self, pass: &mut FilterPass) -> ProcessingResult<PassInputs> {
        compute::check_bindings(
            &pass.shader,
            |handle| self.gpu_buffers.get(handle).is_some(),
            |handle| self.gpu_images.get(handle).is_some(),
            |name| engine_input(&pass.shader, name),
        )?;
        // Fill the engine-owned `filter` uniform (only the fields the shader uses).
        let resolution = Vec2::new(pass.size.x as f32, pass.size.y as f32);
        let texel = Vec2::new(1.0 / resolution.x, 1.0 / resolution.y);
        fill_system(&mut pass.shader, F_RESOLUTION, &resolution);
        fill_system(&mut pass.shader, F_TEXEL_SIZE, &texel);
        fill_system(&mut pass.shader, F_PASS_COUNT, &pass.passes);
        let has_pass_index = find_param_containing_field(&pass.shader, F_PASS_INDEX).is_some();

        let reflection = pass.shader.reflection();
        let named = |slot: (u32, u32)| {
            reflection
                .parameters()
                .find(|p| (p.group(), p.binding()) == slot)
                .and_then(|p| p.name().map(String::from))
        };
        let texture = named(INPUT_TEXTURE);
        let sampler = named(INPUT_SAMPLER);
        Ok(PassInputs {
            texture,
            sampler,
            has_pass_index,
        })
    }

    /// One fullscreen draw reading `source` and writing `destination`
    fn draw(
        &self,
        encoder: &mut CommandEncoder,
        pass: &mut FilterPass,
        inputs: &PassInputs,
        index: u32,
        source: &TextureView,
        destination: &TextureView,
    ) -> ProcessingResult<()> {
        let pipeline = self
            .pipeline_cache
            .get_render_pipeline(pass.pipeline_id)
            .ok_or(ProcessingError::PipelineNotReady(0))?;
        let shader = &mut pass.shader;
        if inputs.has_pass_index {
            let _ = apply_reflect_field(shader, F_PASS_INDEX, &index);
        }
        if let Some(name) = &inputs.texture {
            shader.insert_texture_view(name, source.clone());
        }
        if let Some(name) = &inputs.sampler {
            shader.insert_sampler(name, self.sampler.clone());
        }

        let reflection = shader.reflection();
        let mut bind_groups = Vec::new();
        for (group, desc) in &pass.layouts {
            let layout = self.pipeline_cache.get_bind_group_layout(desc);
            let bindings = reflection.create_bindings(
                *group,
                shader,
                self.render_device,
                self.gpu_images,
                self.gpu_buffers,
            );
            let entries: Vec<BindGroupEntry> = bindings
                .iter()
                .map(|(binding, resource)| BindGroupEntry {
                    binding: *binding,
                    resource: resource.get_binding(),
                })
                .collect();
            bind_groups.push((
                *group,
                self.render_device.create_bind_group(
                    Some("processing_filter_bind_group"),
                    &layout,
                    &entries,
                ),
            ));
        }

        {
            let mut render = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("processing_filter_pass"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: destination,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Load,
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                multiview_mask: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            render.set_pipeline(pipeline);
            for (group, bind_group) in &bind_groups {
                render.set_bind_group(*group, bind_group, &[]);
            }
            render.draw(0..3, 0..1);
        }
        Ok(())
    }
}

fn fill_system(shader: &mut DynamicShader, name: &str, value: &dyn PartialReflect) {
    if find_param_containing_field(shader, name).is_some() {
        let _ = apply_reflect_field(shader, name, value);
    }
}
