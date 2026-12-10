//! A [`Filter`] wraps a shader as a fullscreen pass.

use std::collections::{BTreeSet, HashMap};

use bevy::{
    core_pipeline::FullscreenShader,
    prelude::*,
    render::{
        RenderApp, RenderStartup,
        render_asset::RenderAssets,
        render_resource::{
            BindGroupEntry, BindGroupLayoutDescriptor, CachedPipelineState, CachedRenderPipelineId,
            ColorTargetState, ColorWrites, CommandEncoderDescriptor, FragmentState, LoadOp,
            Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor,
            RenderPipelineDescriptor, Sampler, SamplerDescriptor, StoreOp, Texture,
            TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView,
            TextureViewDescriptor,
        },
        renderer::{RenderDevice, RenderQueue},
        storage::GpuShaderBuffer,
        sync_world::MainEntity,
        texture::GpuImage,
        view::ViewTarget,
    },
    shader::Shader as ShaderAsset,
};
use bevy_naga_reflect::{dynamic_shader::DynamicShader, reflect::ParameterCategory};

use crate::material::custom::{Shader, apply_reflect_field, find_param_containing_field};
use processing_core::error::{ProcessingError, Result};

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
pub struct Filter {
    pub shader: DynamicShader,
    pub entry_point: String,
    pub handle: Handle<ShaderAsset>,
    pub layouts: Vec<(u32, BindGroupLayoutDescriptor)>,
    pub passes: u32,
    pub pipelines: HashMap<TextureFormat, CachedRenderPipelineId>,
}

#[derive(Resource)]
struct FilterSampler(Sampler);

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
        app.init_resource::<FilterRegistry>();
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(RenderStartup, init_filter_sampler);
        }
    }
}

fn init_filter_sampler(mut commands: Commands, render_device: Res<RenderDevice>) {
    let sampler = render_device.create_sampler(&SamplerDescriptor::default());
    commands.insert_resource(FilterSampler(sampler));
}

pub fn create(app: &mut App, shader_entity: Entity) -> Result<Entity> {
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
) -> Result<()> {
    let mut filter = filters
        .get_mut(entity)
        .map_err(|_| ProcessingError::FilterNotFound)?;
    filter.passes = passes.max(1);
    Ok(())
}

/// What a filter needs from its `Filter` component to run
struct FilterPass {
    shader: DynamicShader,
    layouts: Vec<(u32, BindGroupLayoutDescriptor)>,
    pipeline_id: CachedRenderPipelineId,
    size: UVec2,
    passes: u32,
}

/// The filter's pipeline for a target of `format`, compiled and ready
fn prepare(app: &mut App, filter: Entity, format: TextureFormat, size: UVec2) -> Result<FilterPass> {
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

pub fn apply(app: &mut App, graphics: Entity, filter: Entity) -> Result<()> {
    // flush() also extracts the shader asset to the render world.
    crate::graphics::flush(app, graphics)?;
    crate::graphics::invalidate_pixels(app, graphics);

    // The pipeline must target the view target's actual texture format, which
    // bevy may transform from the requested format (HDR, sRGB compositing).
    let (format, size) = app
        .sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(target_info, graphics)
        .unwrap()?;

    let pass = prepare(app, filter, format, size)?;
    app.sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(run_pass, (graphics, pass))
        .unwrap()
}

/// Runs a filter over an image's own pixels
pub fn apply_to_image(app: &mut App, image: Entity, filter: Entity) -> Result<()> {
    // extracts the shader and any image the filter samples to the render world
    app.update();
    crate::image::flush_uploads(app)?;
    let texture = crate::image::texture_for_write(app, image)?;
    let format = texture.format();
    let size = UVec2::new(texture.width(), texture.height());

    let pass = prepare(app, filter, format, size)?;
    app.sub_app_mut(RenderApp)
        .world_mut()
        .run_system_cached_with(run_image_pass, (texture, pass))
        .unwrap()
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    mut registry: ResMut<FilterRegistry>,
) -> Result<()> {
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
    targets: Query<(&MainEntity, &ViewTarget)>,
) -> Result<(TextureFormat, UVec2)> {
    for (main_entity, vt) in targets.iter() {
        if **main_entity == entity {
            let size = vt.main_texture().size();
            return Ok((
                vt.main_texture_format(),
                UVec2::new(size.width, size.height),
            ));
        }
    }
    Err(ProcessingError::GraphicsNotFound)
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
) -> Result<bool> {
    pipeline_cache.process_queue();
    match pipeline_cache.get_render_pipeline_state(id) {
        CachedPipelineState::Ok(_) => Ok(true),
        CachedPipelineState::Err(e) => Err(ProcessingError::PipelineCompileError(format!("{e}"))),
        _ => Ok(false),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_pass(
    In((entity, mut pass)): In<(Entity, FilterPass)>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    filter_sampler: Res<FilterSampler>,
    targets: Query<(&MainEntity, &ViewTarget)>,
) -> Result<()> {
    let mut view_target = None;
    for (main_entity, vt) in targets.iter() {
        if **main_entity == entity {
            view_target = Some(vt);
            break;
        }
    }
    let view_target = view_target.ok_or(ProcessingError::GraphicsNotFound)?;

    let context = PassContext {
        pipeline_cache: &pipeline_cache,
        render_device: &render_device,
        render_queue: &render_queue,
        gpu_images: &gpu_images,
        gpu_buffers: &gpu_buffers,
        sampler: &filter_sampler.0,
    };
    let inputs = context.begin(&mut pass)?;
    for index in 0..pass.passes {
        let post_process = view_target.post_process_write();
        context.draw(
            &mut pass,
            &inputs,
            index,
            post_process.source,
            post_process.destination,
        )?;
    }
    Ok(())
}

/// Each pass draws into a scratch texture, which is then copied over the image
fn run_image_pass(
    In((texture, mut pass)): In<(Texture, FilterPass)>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    gpu_buffers: Res<RenderAssets<GpuShaderBuffer>>,
    filter_sampler: Res<FilterSampler>,
) -> Result<()> {
    let extent = texture.size();
    let scratch = render_device.create_texture(&TextureDescriptor {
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
        pipeline_cache: &pipeline_cache,
        render_device: &render_device,
        render_queue: &render_queue,
        gpu_images: &gpu_images,
        gpu_buffers: &gpu_buffers,
        sampler: &filter_sampler.0,
    };
    let inputs = context.begin(&mut pass)?;
    for index in 0..pass.passes {
        context.draw(&mut pass, &inputs, index, &source, &destination)?;
        let mut encoder =
            render_device.create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_texture(
            scratch.as_image_copy(),
            texture.as_image_copy(),
            extent,
        );
        render_queue.submit(std::iter::once(encoder.finish()));
    }
    Ok(())
}

struct PassContext<'a> {
    pipeline_cache: &'a PipelineCache,
    render_device: &'a RenderDevice,
    render_queue: &'a RenderQueue,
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
    fn begin(&self, pass: &mut FilterPass) -> Result<PassInputs> {
        // Fill the engine-owned `filter` uniform (only the fields the shader uses).
        let resolution = Vec2::new(pass.size.x as f32, pass.size.y as f32);
        let texel = Vec2::new(1.0 / resolution.x, 1.0 / resolution.y);
        fill_system(&mut pass.shader, F_RESOLUTION, &resolution);
        fill_system(&mut pass.shader, F_TEXEL_SIZE, &texel);
        fill_system(&mut pass.shader, F_PASS_COUNT, &pass.passes);
        let has_pass_index = find_param_containing_field(&pass.shader, F_PASS_INDEX).is_some();

        // wesl mangles the imported `processing::filter` bindings, so the screen
        // texture and sampler are bound by their reflected (mangled) names, found by
        // category in group 0.
        let reflection = pass.shader.reflection();
        let mut texture = None;
        let mut sampler = None;
        for param in reflection.parameters().filter(|p| p.group() == 0) {
            match param.category() {
                ParameterCategory::Texture => texture = param.name().map(String::from),
                ParameterCategory::Sampler => sampler = param.name().map(String::from),
                _ => {}
            }
        }
        Ok(PassInputs {
            texture,
            sampler,
            has_pass_index,
        })
    }

    /// One fullscreen draw reading `source` and writing `destination`
    fn draw(
        &self,
        pass: &mut FilterPass,
        inputs: &PassInputs,
        index: u32,
        source: &TextureView,
        destination: &TextureView,
    ) -> Result<()> {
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

        let mut encoder = self
            .render_device
            .create_command_encoder(&CommandEncoderDescriptor::default());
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
        self.render_queue.submit(std::iter::once(encoder.finish()));
        Ok(())
    }
}

fn fill_system(shader: &mut DynamicShader, name: &str, value: &dyn PartialReflect) {
    if find_param_containing_field(shader, name).is_some() {
        let _ = apply_reflect_field(shader, name, value);
    }
}
