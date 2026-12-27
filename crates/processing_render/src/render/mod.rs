pub mod command;
pub mod filter;
pub mod line;
pub mod material;
pub mod mesh_builder;
pub mod pool;
pub mod primitive;
pub mod style;
pub mod transform;

use bevy::{
    camera::Camera3dDepthLoadOp,
    camera::{
        CameraOutputMode, ClearColorConfig, RenderTarget,
        primitives::Aabb,
        visibility::{NoFrustumCulling, RenderLayers},
    },
    ecs::{query::Has, system::SystemParam},
    math::{Affine2, Affine3A, Vec3A},
    mesh::{PrimitiveTopology, VertexAttributeValues},
    pbr::gpu_instance_batch::GpuBatchedMesh3d,
    pbr::wireframe::{WireframeMaterial, WireframeTopology},
    prelude::*,
    render::render_resource::BlendState,
    window::WindowRef,
};
use command::{Blend, CommandBuffer, DrawCommand, ShapeMode, TextureMode};
use line::{LineEnd, LineMaterial, LineMaterials, LineMesh};
use material::{Depth, MaterialKey, ProcessingExtendedMaterial, emissive_radiance};
use pool::{DrawCaches, DrawPool, MaterialDesc, PooledDraw, ShapeKey, WireframeKey};
use primitive::{
    PathSink, ShapeBuilder, TessellationMode, VertexStyle, VertexType, arc_fill, arc_stroke,
    bake_transform, bezier, box_mesh, build_shape_fill, build_shape_lines, build_shape_stroke,
    capsule_mesh, cone_mesh, conical_frustum_mesh, curve, cylinder_mesh, ellipse, empty_mesh, line,
    plane_mesh, quad, sort_triangles, sphere_mesh, tetrahedron_mesh, torus_mesh, triangle,
};
use style::{Fill, StyleStack};
use transform::TransformStack;

use crate::{
    geometry::{BuiltinAttributes, Edges, Geometry, RecordedLines, Topology, layout::VertexLayout},
    gltf::GltfNodeTransform,
    graphics::Queued,
    image::Image,
    light::ProcessingLight,
    material::ProcessingMaterial,
    material::custom::{CustomMaterial, CustomVariants, VariantKey, Variants},
    particles::{Particles, ParticlesDraw},
    render::{
        material::{MaterialHandle, UntypedMaterial},
        primitive::rect,
    },
    text::font::TextContext,
};

pub(crate) const BATCH_INDEX_STEP: f32 = 0.001;

/// Despawned at the graphics' next flush.
#[derive(Component)]
#[relationship(relationship_target = FlushTransients)]
pub struct FlushTransient(pub Entity);

#[derive(Component, Default)]
#[relationship_target(relationship = FlushTransient, linked_spawn)]
pub struct FlushTransients(Vec<Entity>);

/// Despawned when the graphics begins its next draw.
#[derive(Component)]
#[relationship(relationship_target = DrawTransients)]
pub struct DrawTransient(pub Entity);

#[derive(Component, Default)]
#[relationship_target(relationship = DrawTransient, linked_spawn)]
pub struct DrawTransients(Vec<Entity>);

#[derive(SystemParam)]
pub struct RenderResources<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<ProcessingExtendedMaterial>>,
    custom_materials: ResMut<'w, Assets<CustomMaterial>>,
    custom_variants: ResMut<'w, CustomVariants>,
    pbr_variants: ResMut<'w, Variants<ProcessingExtendedMaterial>>,
    line_materials: Res<'w, LineMaterials>,
    line_material_assets: ResMut<'w, Assets<LineMaterial>>,
    wireframe_materials: ResMut<'w, Assets<WireframeMaterial>>,
    batch_materials: ResMut<'w, pool::BatchMaterials>,
    canvas_sizes: Query<
        'w,
        's,
        (
            &'static crate::graphics::Graphics,
            Option<&'static crate::graphics::SurfaceSize>,
        ),
    >,
    particles_materials: ResMut<'w, Assets<crate::particles::material::ParticlesMaterial>>,
    particle_buffers: Query<'w, 's, &'static crate::compute::Buffer>,
}

struct BatchState {
    current_mesh: Option<Mesh>,
    lines: Option<LineBatch>,
    material_key: Option<MaterialKey>,
    /// the depth state of the flush
    depth: Depth,
    /// the current batch's triangles are sorted along `forward` when it is flushed
    depth_sort: bool,
    /// the way the camera looks
    forward: Vec3,
    draw_index: u32,
    render_layers: RenderLayers,
    graphics_entity: Entity,
    /// the segment camera the draws render in, which owns them
    segment: Entity,
    /// the segment's batch meshes, taken for the flush
    batch_pool: pool::BatchPool,
    /// the geometry draws are stored in, while one is being recorded
    recording: Option<Recording>,
}

/// A geometry being recorded: its surface so far and its strokes.
pub struct Recording {
    geometry: Entity,
    mesh: Mesh,
    lines: Option<LineMesh>,
    perspective: bool,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("geometry", &self.geometry)
            .finish_non_exhaustive()
    }
}

/// Camera-facing strokes that share a blend mode and stroke perspective.
struct LineBatch {
    mesh: LineMesh,
    blend_state: Option<BlendState>,
    opaque: bool,
    perspective: bool,
    depth: Depth,
}

impl BatchState {
    fn new(
        graphics_entity: Entity,
        segment: Entity,
        render_layers: RenderLayers,
        forward: Vec3,
    ) -> Self {
        Self {
            current_mesh: None,
            lines: None,
            material_key: None,
            depth: Depth::DEFAULT,
            depth_sort: false,
            forward,
            draw_index: 0,
            render_layers,
            graphics_entity,
            segment,
            batch_pool: pool::BatchPool::default(),
            recording: None,
        }
    }
}

/// Applies a text-style command to `style`.
pub(crate) fn apply_text_style_command(
    style: &mut StyleStack,
    cmd: DrawCommand,
    font: impl Fn(Entity) -> Option<(String, Option<f32>)>,
) {
    match cmd {
        DrawCommand::TextFont(font_entity) => {
            if let Some(entity) = font_entity {
                if let Some((family, size)) = font(entity) {
                    style.text_font_family = Some(family);
                    // a sized font brings its size, as in Processing
                    if let Some(size) = size {
                        style.text_size = size;
                        style.text_leading = None;
                    }
                }
            } else {
                style.text_font_family = None;
            }
        }
        DrawCommand::TextFontFamily(family) => style.text_font_family = Some(family),
        DrawCommand::TextStyle(text_style) => style.text_style = text_style,
        DrawCommand::TextWeight(weight) => style.text_weight = Some(weight),
        DrawCommand::TextVariation { tag, value } => {
            if let Some(existing) = style.text_variations.iter_mut().find(|(t, _)| *t == tag) {
                existing.1 = value;
            } else {
                style.text_variations.push((tag, value));
            }
        }
        DrawCommand::ClearTextVariations => style.text_variations.clear(),
        DrawCommand::TextFeature { tag, value } => {
            if let Some(existing) = style.text_features.iter_mut().find(|(t, _)| *t == tag) {
                existing.1 = value;
            } else {
                style.text_features.push((tag, value));
            }
        }
        DrawCommand::NoTextFeature { tag } => style.text_features.retain(|(t, _)| *t != tag),
        DrawCommand::ClearTextFeatures => style.text_features.clear(),
        DrawCommand::TextSize(size) => {
            style.text_size = size;
            style.text_leading = None;
        }
        DrawCommand::TextAlign { h, v } => {
            style.text_align_h = h;
            style.text_align_v = v;
        }
        DrawCommand::TextLeading(leading) => style.text_leading = Some(leading),
        DrawCommand::TextWrap(mode) => style.text_wrap = mode,
        DrawCommand::TextGlyphColors(colors) => style.text_glyph_colors = Some(colors),
        _ => {}
    }
}

#[derive(Debug, Component)]
pub struct RenderState {
    pub style: StyleStack,
    pub transform: TransformStack,
    pub shape_builder: Option<ShapeBuilder>,
    /// Like Processing, every frame starts with a fresh depth buffer
    pub clear_depth: bool,
    /// set by `mode_3d`; shape strokes face the camera
    pub three_d: bool,
    /// set by `normal()` inside a shape, for the vertices that follow
    pub shape_normal: Option<Vec3>,
    /// outside the style stack, like P3D
    pub texture_mode: TextureMode,
    /// stroke weight is in world units instead of pixels
    pub stroke_perspective: bool,
    /// outside the style stack, like P3D's hints; changing it flushes the draws before it
    pub depth: Depth,
    /// translucent triangles are drawn back to front
    pub depth_sort: bool,
    /// outside the style stack, like P3D; 0 is Catmull-Rom
    pub curve_tightness: f32,
    /// this frame's ambient light, in linear color
    pub ambient: Vec3,
    /// a light was used this frame; the draws after it are lit
    pub lit: bool,
    /// kept across flushes until `EndGeometry`
    pub recording: Option<Recording>,
}

impl RenderState {
    pub fn new() -> Self {
        Self {
            style: StyleStack::new(),
            transform: TransformStack::new(),
            shape_builder: None,
            clear_depth: true,
            three_d: false,
            shape_normal: None,
            texture_mode: TextureMode::default(),
            stroke_perspective: false,
            depth: Depth::DEFAULT,
            depth_sort: false,
            curve_tightness: 0.0,
            ambient: Vec3::ZERO,
            lit: false,
            recording: None,
        }
    }

    pub fn reset(&mut self) {
        self.style = StyleStack::new();
        self.transform = TransformStack::new();
        self.shape_builder = None;
        self.three_d = false;
        self.shape_normal = None;
        self.texture_mode = TextureMode::default();
        self.stroke_perspective = false;
        self.depth = Depth::DEFAULT;
        self.depth_sort = false;
        self.curve_tightness = 0.0;
        self.lit = false;
    }

    pub fn begin_frame(&mut self) {
        self.transform = TransformStack::new();
        self.style.clear_saved();
        self.shape_builder = None;
        self.clear_depth = true;
        self.ambient = Vec3::ZERO;
        self.lit = false;
    }

    /// The style's material, lit once a light has been used this frame.
    pub fn material_key(&self) -> MaterialKey {
        match &self.style.material_key {
            key @ MaterialKey::Color { .. } if self.lit => key.as_pbr().into(),
            key => key.clone(),
        }
    }

    pub fn fill_is_transparent(&self) -> bool {
        self.style
            .fill
            .color()
            .map(|c| c.alpha() < 1.0)
            .unwrap_or(false)
    }

    pub fn stroke_is_transparent(&self) -> bool {
        self.style
            .stroke_color
            .map(|c| c.alpha() < 1.0)
            .unwrap_or(false)
    }
}

impl Default for RenderState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn flush_draw_commands(
    In(pass): In<crate::graphics::PassInput>,
    mut res: RenderResources,
    mut graphics: Query<(
        Entity,
        &mut CommandBuffer,
        &mut RenderState,
        Has<crate::graphics::Present>,
        Option<&RenderTarget>,
        &crate::color::ColorMode,
        &Transform,
    )>,
    mut segments: Query<
        (
            &RenderLayers,
            &mut Camera,
            &mut Camera3d,
            &mut crate::image::BackgroundBlit,
            &mut DrawPool,
            &mut pool::BatchPool,
        ),
        With<crate::graphics::SegmentOf>,
    >,
    mut caches: Local<DrawCaches>,
    p_windows: Query<&Window>,
    p_images: Query<&Image>,
    p_geometries: Query<(&Geometry, Option<&GltfNodeTransform>)>,
    p_material_handles: Query<Ref<MaterialHandle>>,
    mut p_particles: Query<&mut Particles>,
    p_particle_buffers: Query<&crate::compute::Buffer>,
    builtin_attributes: Res<crate::geometry::attribute::BuiltinAttributes>,
    p_fonts: Query<&crate::text::font::Font>,
    text_cx: Res<TextContext>,
    p_lights: Query<(&ProcessingLight, &Transform)>,
    frame: Res<crate::time::ProcessingFrame>,
) {
    res.custom_variants.begin(&res.custom_materials);
    res.pbr_variants.begin(&res.materials);

    'pass: {
        let Ok((graphics_entity, mut cmd_buffer, mut state, presents, target, color_mode, view)) =
            graphics.get_mut(pass.graphics)
        else {
            break 'pass;
        };
        let segment = pass.segment;
        let Ok((
            render_layers,
            mut camera,
            mut camera_3d,
            mut background_blit,
            mut pool,
            mut batch_pool,
        )) = segments.get_mut(segment)
        else {
            break 'pass;
        };
        background_blit.0 = None;
        pool.begin(&mut res.commands, render_layers);
        let mut draws = MeshDraws {
            pool: &mut pool,
            caches: &mut caches,
            // in LINEAR color mode an inexact fill stays in the material
            quantize_fill: !matches!(color_mode.space, crate::color::ColorSpace::Linear),
        };
        // an opaque window ignores background alpha
        let opaque_window = matches!(
            target,
            Some(RenderTarget::Window(WindowRef::Entity(window)))
                if p_windows.get(*window).is_ok_and(|w| !w.transparent)
        );

        // color is kept unless `background()` opens the pass; depth is kept only within a frame
        camera.clear_color = ClearColorConfig::None;
        camera_3d.depth_load_op = if std::mem::take(&mut state.clear_depth) {
            Camera3dDepthLoadOp::Clear(0.0)
        } else {
            Camera3dDepthLoadOp::Load
        };

        let mut draw_commands = cmd_buffer.take_commands();
        let mut batch = BatchState::new(
            graphics_entity,
            segment,
            render_layers.clone(),
            view.forward().as_vec3(),
        );
        batch.batch_pool = std::mem::take(&mut *batch_pool);
        batch.batch_pool.begin();
        batch.recording = state.recording.take();
        let mut pending = draw_commands.drain(..);
        let mut drained = true;

        while let Some(cmd) = pending.next() {
            // check whether we are the first flush after a present
            let opens_pass = |batch: &BatchState| {
                batch.draw_index == 0 && batch.current_mesh.is_none() && batch.lines.is_none()
            };
            match cmd {
                DrawCommand::Light(entity) => {
                    state.lit = true;
                    if let Ok((light, transform)) = p_lights.get(entity) {
                        let placed = crate::light::place(state.transform.current(), transform);
                        crate::light::spawn_bevy_light(
                            &mut res.commands,
                            graphics_entity,
                            render_layers,
                            light.0,
                            placed,
                        );
                    }
                }
                DrawCommand::AmbientLight { color, strength } => {
                    state.lit = true;
                    state.ambient += color.to_linear().to_vec3() * strength;
                }
                DrawCommand::Fill(color) => {
                    state.style.fill = Fill::Color(in_range(color));
                }
                DrawCommand::FillBuffer(buf_entity) => {
                    state.style.fill = Fill::Buffer(buf_entity);
                }
                DrawCommand::NoFill => {
                    state.style.fill = Fill::None;
                }
                DrawCommand::StrokeColor(color) => {
                    state.style.stroke_color = Some(in_range(color));
                }
                DrawCommand::NoStroke => {
                    state.style.stroke_color = None;
                }
                DrawCommand::StrokeWeight(weight) => {
                    state.style.stroke_weight = weight;
                }
                DrawCommand::StrokeCap(cap) => {
                    state.style.stroke_config.line_cap = cap;
                }
                DrawCommand::StrokeJoin(join) => {
                    state.style.stroke_config.line_join = join;
                }
                DrawCommand::Roughness(r) => {
                    let mut pbr = state.style.material_key.as_pbr();
                    pbr.roughness = (r * 255.0) as u8;
                    pbr.blend_state = None;
                    state.style.material_key = pbr.into();
                }
                DrawCommand::Metallic(m) => {
                    let mut pbr = state.style.material_key.as_pbr();
                    pbr.metallic = (m * 255.0) as u8;
                    pbr.blend_state = None;
                    state.style.material_key = pbr.into();
                }
                DrawCommand::Emissive(color) => {
                    let mut pbr = state.style.material_key.as_pbr();
                    pbr.emissive = emissive_radiance(color);
                    pbr.blend_state = None;
                    state.style.material_key = pbr.into();
                }
                DrawCommand::Texture(entity) => {
                    state.style.texture_size = None;
                    state.style.texture = Some(entity);
                    if let Ok(img) = p_images.get(entity) {
                        state.style.texture_size =
                            Some(Vec2::new(img.size.width as f32, img.size.height as f32));
                        // a texture leaves the material lit or unlit as it was
                        match &mut state.style.material_key {
                            MaterialKey::Color {
                                transparent,
                                background_image,
                                ..
                            } => {
                                *background_image = Some(img.handle.clone());
                                *transparent = img.translucent;
                            }
                            key => {
                                let mut pbr = key.as_pbr();
                                pbr.base_color_texture = Some(img.handle.clone());
                                pbr.transparent = img.translucent;
                                *key = pbr.into();
                            }
                        }
                    }
                }
                DrawCommand::TextureMode(mode) => {
                    state.texture_mode = mode;
                }
                DrawCommand::StrokePerspective(perspective) => {
                    state.stroke_perspective = perspective;
                }
                DrawCommand::DepthSort(sort) => {
                    state.depth_sort = sort;
                }
                DrawCommand::CurveTightness(tightness) => {
                    state.curve_tightness = tightness;
                    if let Some(shape) = &mut state.shape_builder {
                        shape.curve_tightness = tightness;
                    }
                }
                DrawCommand::NoTexture => {
                    state.style.texture_size = None;
                    state.style.texture = None;
                    match &mut state.style.material_key {
                        MaterialKey::Color {
                            transparent,
                            background_image,
                            ..
                        } => {
                            *background_image = None;
                            *transparent = false;
                        }
                        MaterialKey::Pbr {
                            base_color_texture,
                            transparent,
                            ..
                        } => {
                            *base_color_texture = None;
                            *transparent = false;
                        }
                        MaterialKey::Custom { .. } => {}
                    }
                }
                DrawCommand::TextureTransform(transform) => match &mut state.style.material_key {
                    MaterialKey::Color { uv_transform, .. } => *uv_transform = transform,
                    key => {
                        let mut pbr = key.as_pbr();
                        pbr.uv_transform = transform;
                        *key = pbr.into();
                    }
                },
                DrawCommand::Unlit => {
                    state.lit = false;
                    state.style.material_key = state.style.material_key.as_unlit();
                }
                DrawCommand::RectMode(mode) => {
                    state.style.rect_mode = mode;
                }
                DrawCommand::EllipseMode(mode) => {
                    state.style.ellipse_mode = mode;
                }
                DrawCommand::Rect { x, y, w, h, radii } => {
                    let (x, y, w, h) = apply_shape_mode(state.style.rect_mode, x, y, w, h);
                    let stroke_config = state.style.stroke_config;
                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            rect(
                                mesh,
                                x,
                                y,
                                w,
                                h,
                                radii,
                                color,
                                TessellationMode::Fill,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );

                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            rect(
                                mesh,
                                x,
                                y,
                                w,
                                h,
                                radii,
                                color,
                                TessellationMode::Stroke(weight),
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Ellipse { cx, cy, w, h } => {
                    // apply_shape_mode converts to top-left corner form, then we
                    // compute center from that
                    let (x, y, w, h) = apply_shape_mode(state.style.ellipse_mode, cx, cy, w, h);
                    let cx = x + w / 2.0;
                    let cy = y + h / 2.0;
                    let stroke_config = state.style.stroke_config;
                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            ellipse(
                                mesh,
                                cx,
                                cy,
                                w,
                                h,
                                color,
                                TessellationMode::Fill,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );

                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            ellipse(
                                mesh,
                                cx,
                                cy,
                                w,
                                h,
                                color,
                                TessellationMode::Stroke(weight),
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Line { from, to } => {
                    if state.three_d || from.z != 0.0 || to.z != 0.0 {
                        // a line in space faces the camera
                        if let Some((color, weight)) = state.style.stroke() {
                            let end = |position| LineEnd {
                                position,
                                color,
                                weight,
                            };
                            line_batch(&mut res, &mut batch, &state, &p_material_handles)
                                .segment(end(from), end(to));
                        }
                    } else {
                        let stroke_config = state.style.stroke_config;
                        add_stroke(
                            &mut res,
                            &mut batch,
                            &state,
                            |sink, color, weight| {
                                line(
                                    sink,
                                    from.x,
                                    from.y,
                                    to.x,
                                    to.y,
                                    color,
                                    weight,
                                    &stroke_config,
                                )
                            },
                            &p_material_handles,
                        );
                    }
                }
                DrawCommand::Triangle {
                    x1,
                    y1,
                    x2,
                    y2,
                    x3,
                    y3,
                } => {
                    let stroke_config = state.style.stroke_config;
                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            triangle(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                color,
                                TessellationMode::Fill,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );

                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            triangle(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                color,
                                TessellationMode::Stroke(weight),
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Quad {
                    x1,
                    y1,
                    x2,
                    y2,
                    x3,
                    y3,
                    x4,
                    y4,
                } => {
                    let stroke_config = state.style.stroke_config;
                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            quad(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                x4,
                                y4,
                                color,
                                TessellationMode::Fill,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );

                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            quad(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                x4,
                                y4,
                                color,
                                TessellationMode::Stroke(weight),
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Point { at } => {
                    if state.three_d || at.z != 0.0 {
                        // a point in space is a dot that faces the camera
                        if let Some((color, weight)) = state.style.stroke() {
                            line_batch(&mut res, &mut batch, &state, &p_material_handles).point(
                                LineEnd {
                                    position: at,
                                    color,
                                    weight,
                                },
                            );
                        }
                    } else if let Some((color, d)) = state.style.stroke()
                        && let Some(material_key) = material_key_with_colors(&state, &[color])
                    {
                        let stroke_config = state.style.stroke_config;
                        batch_write(
                            &mut res,
                            &mut batch,
                            &state,
                            material_key,
                            &p_material_handles,
                            |mesh| {
                                ellipse(
                                    mesh,
                                    at.x,
                                    at.y,
                                    d,
                                    d,
                                    color,
                                    TessellationMode::Fill,
                                    &stroke_config,
                                )
                            },
                        );
                    }
                }
                DrawCommand::Arc {
                    cx,
                    cy,
                    w,
                    h,
                    start,
                    stop,
                    mode,
                } => {
                    let Some((start, stop)) = arc_angles(start, stop) else {
                        continue;
                    };
                    let (x, y, w, h) = apply_shape_mode(state.style.ellipse_mode, cx, cy, w, h);
                    let cx = x + w / 2.0;
                    let cy = y + h / 2.0;
                    let stroke_config = state.style.stroke_config;
                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            arc_fill(mesh, cx, cy, w, h, start, stop, mode, color, &stroke_config)
                        },
                        &p_material_handles,
                    );

                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            arc_stroke(
                                mesh,
                                cx,
                                cy,
                                w,
                                h,
                                start,
                                stop,
                                mode,
                                color,
                                weight,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Bezier {
                    x1,
                    y1,
                    x2,
                    y2,
                    x3,
                    y3,
                    x4,
                    y4,
                } => {
                    let stroke_config = state.style.stroke_config;
                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            bezier(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                x4,
                                y4,
                                color,
                                weight,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Curve {
                    x1,
                    y1,
                    x2,
                    y2,
                    x3,
                    y3,
                    x4,
                    y4,
                } => {
                    let stroke_config = state.style.stroke_config;
                    let tightness = state.curve_tightness;
                    add_stroke(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color, weight| {
                            curve(
                                mesh,
                                x1,
                                y1,
                                x2,
                                y2,
                                x3,
                                y3,
                                x4,
                                y4,
                                tightness,
                                color,
                                weight,
                                &stroke_config,
                            )
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::BeginShape { kind } => {
                    state.shape_builder = Some(ShapeBuilder::new(kind, state.curve_tightness));
                    state.shape_normal = None;
                }
                DrawCommand::ShapeNormal(normal) => {
                    state.shape_normal = normal.try_normalize();
                }
                DrawCommand::ShapeVertex { position, uv } => {
                    let style = vertex_style(&state, uv);
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.push_vertex(VertexType::Normal(position), style);
                    }
                }
                DrawCommand::ShapeBezierVertex { c1, c2, to } => {
                    let style = vertex_style(&state, None);
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.push_vertex(VertexType::CubicBezier { c1, c2, to }, style);
                    }
                }
                DrawCommand::ShapeQuadraticVertex { c, to } => {
                    let style = vertex_style(&state, None);
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.push_vertex(VertexType::QuadraticBezier { c, to }, style);
                    }
                }
                DrawCommand::ShapeCurveVertex { to } => {
                    let style = vertex_style(&state, None);
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.push_vertex(VertexType::CurveVertex(to), style);
                    }
                }
                DrawCommand::BeginContour => {
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.begin_contour();
                    }
                }
                DrawCommand::EndContour => {
                    if let Some(ref mut sb) = state.shape_builder {
                        sb.end_contour();
                    }
                }
                DrawCommand::EndShape { close } => {
                    if let Some(sb) = state.shape_builder.take() {
                        let stroke_config = state.style.stroke_config;
                        // a shape that leaves the z = 0 plane is in space whatever the mode
                        let in_space = state.three_d || !sb.is_flat();
                        let matrix_scale = matrix_scale(state.transform.current());

                        let textured = state.style.material_key.has_texture();
                        if (state.style.fill.color().is_some() || textured)
                            && let Some(key) = material_key_with_colors(&state, &sb.fill_colors())
                        {
                            // a lit shape in space is lit on both faces
                            let key = if in_space { key.two_sided() } else { key };
                            batch_write(
                                &mut res,
                                &mut batch,
                                &state,
                                key,
                                &p_material_handles,
                                |mesh| build_shape_fill(mesh, &sb, close, in_space, matrix_scale),
                            );
                        }

                        if state.style.stroke_color.is_some() && in_space {
                            // in space a stroke faces the camera
                            build_shape_lines(
                                line_batch(&mut res, &mut batch, &state, &p_material_handles),
                                &sb,
                                close,
                                matrix_scale,
                            );
                        } else if state.style.stroke_color.is_some()
                            && let Some(key) = material_key_with_colors(&state, &sb.stroke_colors())
                        {
                            batch_write(
                                &mut res,
                                &mut batch,
                                &state,
                                key,
                                &p_material_handles,
                                |mesh| build_shape_stroke(mesh, &sb, close, &stroke_config),
                            );
                        }
                    }
                }
                DrawCommand::Tint(color) => {
                    state.style.tint_color = Some(in_range(color));
                }
                DrawCommand::NoTint => {
                    state.style.tint_color = None;
                }
                DrawCommand::ImageMode(mode) => {
                    state.style.image_mode = mode;
                }
                DrawCommand::Image {
                    entity,
                    dx,
                    dy,
                    d_width,
                    d_height,
                    sx,
                    sy,
                    s_width,
                    s_height,
                } => {
                    let Some(p_image) = p_images.get(entity).ok() else {
                        warn!("Could not find PImage for entity {:?}", entity);
                        continue;
                    };

                    let img_w = p_image.size.width as f32;
                    let img_h = p_image.size.height as f32;
                    let dw = d_width.unwrap_or(img_w);
                    let dh = d_height.unwrap_or(img_h);
                    let (x, y, w, h) = apply_shape_mode(state.style.image_mode, dx, dy, dw, dh);

                    let uv_xform = match (sx, sy, s_width, s_height) {
                        (Some(sx), Some(sy), Some(sw), Some(sh)) => {
                            Affine2::from_scale_angle_translation(
                                Vec2::new(sw / img_w, sh / img_h),
                                0.0,
                                Vec2::new(sx / img_w, sy / img_h),
                            )
                        }
                        _ => Affine2::IDENTITY,
                    };

                    let tint = state.style.tint_color.unwrap_or(Color::WHITE);
                    let material_key = styled(
                        &state,
                        MaterialKey::Color {
                            transparent: tint.alpha() < 1.0 || p_image.translucent,
                            background_image: Some(p_image.handle.clone()),
                            uv_transform: uv_xform,
                            blend_state: state.style.blend_state,
                        },
                    );
                    let stroke_config = state.style.stroke_config;

                    flush_batch(&mut res, &mut batch, &p_material_handles);
                    batch_write(
                        &mut res,
                        &mut batch,
                        &state,
                        material_key,
                        &p_material_handles,
                        |mesh| {
                            rect(
                                mesh,
                                x,
                                y,
                                w,
                                h,
                                [0.0; 4],
                                tint,
                                TessellationMode::Fill,
                                &stroke_config,
                            )
                        },
                    );
                    flush_batch(&mut res, &mut batch, &p_material_handles);
                }
                DrawCommand::BackgroundColor(color) => {
                    if !opens_pass(&batch) {
                        cmd_buffer.commands =
                            std::iter::once(cmd).chain(pending.by_ref()).collect();
                        drained = false;
                        break;
                    }
                    let color = if opaque_window {
                        color.with_alpha(1.0)
                    } else {
                        color
                    };
                    camera.clear_color = ClearColorConfig::Custom(color);
                    camera_3d.depth_load_op = Camera3dDepthLoadOp::Clear(0.0);
                    background_blit.0 = None;
                }
                DrawCommand::BackgroundImage(entity) => {
                    let Some(p_image) = p_images.get(entity).ok() else {
                        warn!("Could not find PImage for entity {:?}", entity);
                        continue;
                    };
                    if !opens_pass(&batch) {
                        cmd_buffer.commands =
                            std::iter::once(cmd).chain(pending.by_ref()).collect();
                        drained = false;
                        break;
                    }
                    // the image is blitted over the target before the pass, which loads it
                    camera.clear_color = ClearColorConfig::None;
                    camera_3d.depth_load_op = Camera3dDepthLoadOp::Clear(0.0);
                    background_blit.0 = Some(p_image.handle.clone());
                }
                DrawCommand::PushMatrix
                | DrawCommand::PopMatrix
                | DrawCommand::ResetMatrix
                | DrawCommand::ApplyMatrix(_)
                | DrawCommand::Translate(_)
                | DrawCommand::Rotate { .. }
                | DrawCommand::Scale(_)
                | DrawCommand::ShearX { .. }
                | DrawCommand::ShearY { .. } => {
                    state.transform.apply_command(&cmd);
                }
                DrawCommand::PushStyle => state.style.push(),
                DrawCommand::PopStyle => state.style.pop(),
                DrawCommand::BeginGeometry(entity) => {
                    state.transform.apply_command(&cmd);
                    batch.recording = Some(Recording {
                        geometry: entity,
                        mesh: empty_mesh(),
                        lines: None,
                        perspective: state.stroke_perspective,
                    });
                }
                DrawCommand::EndGeometry => {
                    let Some(recording) = batch.recording.take() else {
                        continue;
                    };
                    state.transform.apply_command(&cmd);
                    finish_recording(&mut res, recording, &p_geometries);
                }
                DrawCommand::Geometry(entity) => {
                    let Some((geometry, node_transform)) = p_geometries.get(entity).ok() else {
                        warn!("Could not find Geometry for entity {:?}", entity);
                        continue;
                    };

                    let topology = res
                        .meshes
                        .get(&geometry.handle)
                        .map(|mesh| mesh.primitive_topology())
                        .unwrap_or_default();
                    let triangles = topology.is_triangles();
                    // an SVG keeps its own style until its colors are cleared
                    let styled = geometry.unpainted.is_some();
                    let paint = if styled {
                        MeshPaint::Own
                    } else if triangles {
                        MeshPaint::Surface {
                            edges: match geometry.edges {
                                Edges::Triangles => Some(WireframeTopology::Triangles),
                                Edges::Quads => Some(WireframeTopology::Quads),
                                Edges::None => None,
                            },
                        }
                    } else {
                        MeshPaint::Lines
                    };

                    let first_layer = batch.draw_index;
                    draw_mesh3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        Mesh3dDraw {
                            mesh: geometry.handle.clone(),
                            translucent: geometry.translucent,
                            // a geometry parented in a gltf scene keeps its node transform
                            // TODO: think about how hierarchies should work, especially for retained
                            local: node_transform.map(|nt| nt.0),
                            paint,
                            hairline: topology == PrimitiveTopology::TriangleStrip,
                            layered: geometry.layers > 1,
                        },
                        &p_material_handles,
                    );
                    if let Some(strokes) = &geometry.strokes {
                        batch.draw_index = first_layer + 1;
                        draw_mesh3d(
                            &mut res,
                            &mut batch,
                            &state,
                            &mut draws,
                            Mesh3dDraw {
                                mesh: strokes.mesh.clone(),
                                translucent: strokes.translucent,
                                local: node_transform.map(|nt| nt.0),
                                paint: if strokes.colored {
                                    MeshPaint::Own
                                } else {
                                    MeshPaint::Strokes
                                },
                                hairline: false,
                                layered: geometry.layers > 1,
                            },
                            &p_material_handles,
                        );
                    }
                    batch.draw_index = batch.draw_index.max(first_layer + geometry.layers);
                    if let Some(lines) = &geometry.lines {
                        draw_recorded_lines(
                            &mut res,
                            &mut batch,
                            &state,
                            lines,
                            node_transform.map(|nt| nt.0),
                            &p_material_handles,
                        );
                    }
                }
                DrawCommand::Particles {
                    particles,
                    geometry: None,
                    topology,
                } => {
                    let Ok(mut particles_data) = p_particles.get_mut(particles) else {
                        warn!("Could not find Particles for entity {:?}", particles);
                        continue;
                    };

                    let position_attr = builtin_attributes.position;
                    let Some(&buffer_entity) = particles_data.buffers.get(&position_attr) else {
                        warn!(
                            "particles(p) with no geometry needs a materialized `position` buffer"
                        );
                        continue;
                    };
                    let Ok(buffer) = p_particle_buffers.get(buffer_entity) else {
                        warn!("position buffer {:?} has no compute::Buffer", buffer_entity);
                        continue;
                    };
                    let position = buffer.handle.clone();
                    let count = particles_data.capacity;

                    let (index, indirect) = match particles_data.connectivity {
                        Some(connectivity) => {
                            let (Ok(index_buf), Ok(indirect_buf)) = (
                                p_particle_buffers.get(connectivity.index_buffer),
                                p_particle_buffers.get(connectivity.indirect_buffer),
                            ) else {
                                warn!("connectivity buffers for {:?} not found", particles);
                                continue;
                            };
                            (
                                Some(index_buf.handle.clone()),
                                Some(indirect_buf.handle.clone()),
                            )
                        }
                        None => (None, None),
                    };

                    let color = particles_data
                        .buffers
                        .get(&builtin_attributes.color)
                        .and_then(|&e| p_particle_buffers.get(e).ok())
                        .map(|b| b.handle.clone());
                    let normal = particles_data
                        .buffers
                        .get(&builtin_attributes.normal)
                        .and_then(|&e| p_particle_buffers.get(e).ok())
                        .map(|b| b.handle.clone());
                    let render_layers = batch.render_layers.clone();

                    flush_batch(&mut res, &mut batch, &p_material_handles);

                    let raster_draw = crate::particles::point_render::ParticleRasterDraw {
                        position,
                        count,
                        topology,
                        index,
                        indirect,
                        color,
                        normal,
                        blend: state.style.blend_state,
                        depth: state.depth,
                    };
                    particles_data.raster_draws.draw(
                        &mut res.commands,
                        raster_draw.clone(),
                        &render_layers,
                        || raster_draw,
                        |commands| {
                            commands
                                .spawn((Transform::default(), NoFrustumCulling))
                                .id()
                        },
                    );

                    batch.draw_index += 1;
                }
                DrawCommand::Particles {
                    particles,
                    geometry: Some(geometry),
                    topology: _,
                } => {
                    let Some((geometry_data, _)) = p_geometries.get(geometry).ok() else {
                        warn!("Could not find Geometry for entity {:?}", geometry);
                        continue;
                    };
                    let Ok(mut particles_data) = p_particles.get_mut(particles) else {
                        warn!("Could not find Particles for entity {:?}", particles);
                        continue;
                    };

                    let material_handle = if let Fill::Buffer(buf_entity) = state.style.fill {
                        match particles_fill_material(
                            &mut res,
                            buf_entity,
                            &state.material_key(),
                            state.depth,
                        ) {
                            Some(h) => h,
                            None => {
                                warn!("fill(buffer) entity {:?} not found", buf_entity);
                                continue;
                            }
                        }
                    } else {
                        let material_key = material_key_with_fill(&state);
                        match &material_key {
                            MaterialKey::Custom {
                                entity: mat_entity,
                                blend_state,
                            } => {
                                let Some(untyped) = p_material_handles.get(*mat_entity).ok() else {
                                    warn!("Could not find material for entity {:?}", mat_entity);
                                    continue;
                                };
                                material_variant(
                                    &mut res,
                                    &untyped,
                                    *blend_state,
                                    state.depth,
                                    false,
                                )
                            }
                            _ => {
                                let depth = state.depth;
                                let depth_bias = if material_key.is_blended() || depth.sorted() {
                                    sort_bias(batch.draw_index)
                                } else {
                                    0.0
                                };
                                let desc = MaterialDesc {
                                    key: material_key.clone(),
                                    base_color: None,
                                    instance_fill: false,
                                    depth_bias: depth_bias.to_bits(),
                                    depth,
                                };
                                let materials = &mut res.materials;
                                res.batch_materials.0.get_or_insert_with(desc, || {
                                    material_key.to_material(materials, depth_bias, depth)
                                })
                            }
                        }
                    };

                    flush_batch(&mut res, &mut batch, &p_material_handles);

                    let mesh_handle = geometry_data.handle.clone();
                    let capacity = particles_data.capacity;
                    let render_layers = batch.render_layers.clone();
                    let key = (mesh_handle.id(), material_handle.id());
                    particles_data.draws.draw(
                        &mut res.commands,
                        key,
                        &render_layers,
                        || {
                            (
                                GpuBatchedMesh3d {
                                    mesh: mesh_handle,
                                    max_capacity: capacity,
                                },
                                UntypedMaterial(material_handle),
                            )
                        },
                        |commands| {
                            commands
                                .spawn((
                                    Aabb {
                                        center: Vec3A::ZERO,
                                        half_extents: Vec3A::splat(1000.0),
                                    },
                                    ParticlesDraw { particles },
                                ))
                                .id()
                        },
                    );

                    batch.draw_index += 1;
                }
                DrawCommand::BlendMode(blend) => {
                    state.style.opaque = blend == Some(Blend::Opaque);
                    state.style.blend_state = match blend {
                        Some(Blend::Equation(blend_state)) => Some(blend_state),
                        Some(Blend::Opaque) | None => None,
                    };
                }
                DrawCommand::Material(entity) => {
                    state.style.material_key = MaterialKey::Custom {
                        entity,
                        blend_state: None,
                    };
                }
                DrawCommand::Box {
                    width,
                    height,
                    depth,
                } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Box,
                        Vec3::new(width, height, depth),
                        |unit| {
                            if unit {
                                box_mesh(1.0, 1.0, 1.0)
                            } else {
                                box_mesh(width, height, depth)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Sphere {
                    radius,
                    sectors,
                    stacks,
                } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Sphere { sectors, stacks },
                        Vec3::splat(radius),
                        |unit| {
                            if unit {
                                sphere_mesh(1.0, sectors, stacks)
                            } else {
                                sphere_mesh(radius, sectors, stacks)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Cylinder {
                    radius,
                    height,
                    detail,
                } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Cylinder { detail },
                        Vec3::new(radius, height, radius),
                        |unit| {
                            if unit {
                                cylinder_mesh(1.0, 1.0, detail)
                            } else {
                                cylinder_mesh(radius, height, detail)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Cone {
                    radius,
                    height,
                    detail,
                } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Cone { detail },
                        Vec3::new(radius, height, radius),
                        |unit| {
                            if unit {
                                cone_mesh(1.0, 1.0, detail)
                            } else {
                                cone_mesh(radius, height, detail)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Torus {
                    radius,
                    tube_radius,
                    major_segments,
                    minor_segments,
                } => {
                    // the tube's share of the radius shapes the mesh; the radius scales it
                    let tube = tube_radius / radius;
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Torus {
                            tube: tube.to_bits(),
                            major: major_segments,
                            minor: minor_segments,
                        },
                        Vec3::splat(radius),
                        |unit| {
                            if unit {
                                torus_mesh(1.0, tube, major_segments, minor_segments)
                            } else {
                                torus_mesh(radius, tube_radius, major_segments, minor_segments)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Plane { width, height } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Plane,
                        Vec3::new(width, 1.0, height),
                        |unit| {
                            if unit {
                                plane_mesh(1.0, 1.0)
                            } else {
                                plane_mesh(width, height)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Capsule {
                    radius,
                    length,
                    detail,
                } => {
                    let unit_length = length / radius;
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Capsule {
                            length: unit_length.to_bits(),
                            detail,
                        },
                        Vec3::splat(radius),
                        |unit| {
                            if unit {
                                capsule_mesh(1.0, unit_length, detail)
                            } else {
                                capsule_mesh(radius, length, detail)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::ConicalFrustum {
                    radius_top,
                    radius_bottom,
                    height,
                    detail,
                } => {
                    let top = radius_top / radius_bottom;
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::ConicalFrustum {
                            top: top.to_bits(),
                            detail,
                        },
                        Vec3::new(radius_bottom, height, radius_bottom),
                        |unit| {
                            if unit {
                                conical_frustum_mesh(top, 1.0, 1.0, detail)
                            } else {
                                conical_frustum_mesh(radius_top, radius_bottom, height, detail)
                            }
                        },
                        &p_material_handles,
                    );
                }
                DrawCommand::Tetrahedron { radius } => {
                    add_shape3d(
                        &mut res,
                        &mut batch,
                        &state,
                        &mut draws,
                        ShapeKey::Tetrahedron,
                        Vec3::splat(radius),
                        |unit| {
                            if unit {
                                tetrahedron_mesh(1.0)
                            } else {
                                tetrahedron_mesh(radius)
                            }
                        },
                        &p_material_handles,
                    );
                }
                cmd @ (DrawCommand::TextFont(_)
                | DrawCommand::TextFontFamily(_)
                | DrawCommand::TextStyle(_)
                | DrawCommand::TextWeight(_)
                | DrawCommand::TextVariation { .. }
                | DrawCommand::ClearTextVariations
                | DrawCommand::TextFeature { .. }
                | DrawCommand::NoTextFeature { .. }
                | DrawCommand::ClearTextFeatures
                | DrawCommand::TextSize(_)
                | DrawCommand::TextAlign { .. }
                | DrawCommand::TextLeading(_)
                | DrawCommand::TextWrap(_)
                | DrawCommand::TextGlyphColors(_)) => {
                    apply_text_style_command(&mut state.style, cmd, |entity| {
                        p_fonts
                            .get(entity)
                            .ok()
                            .map(|f| (f.family_name.clone(), f.size))
                    });
                }
                DrawCommand::Text {
                    content,
                    x,
                    y,
                    z,
                    max_w,
                    max_h,
                    stroke_weight,
                } => {
                    // rectMode applies to the bounding-box form
                    let (x, y, max_w, max_h) = if let (Some(w), Some(h)) = (max_w, max_h) {
                        let (bx, by, bw, bh) = apply_shape_mode(state.style.rect_mode, x, y, w, h);
                        (bx, by, Some(bw), Some(bh))
                    } else {
                        (x, y, max_w, max_h)
                    };

                    let mut text_params =
                        primitive::text::OwnedTextParams::from_render_state(&state, max_w, max_h);
                    // per-glyph colors apply to this one text() call only
                    text_params.glyph_colors = state.style.text_glyph_colors.take();
                    let text_cx = text_cx.clone();

                    if z != 0.0 {
                        state
                            .transform
                            .apply(Affine3A::from_translation(Vec3::new(0.0, 0.0, z)));
                    }

                    add_fill(
                        &mut res,
                        &mut batch,
                        &state,
                        |mesh, color| {
                            primitive::text::text(
                                mesh,
                                &content,
                                x,
                                y,
                                color,
                                &text_params.as_params(),
                                &text_cx,
                            );
                        },
                        &p_material_handles,
                    );

                    if let Some(weight) = stroke_weight {
                        add_stroke_weighted(
                            &mut res,
                            &mut batch,
                            &state,
                            weight,
                            |mesh, color, weight| {
                                // per-glyph fill colors don't apply to the stroke
                                let mut params = text_params.as_params();
                                params.glyph_colors = None;
                                primitive::text::text_stroke(
                                    mesh, &content, x, y, color, weight, &params, &text_cx,
                                );
                            },
                            &p_material_handles,
                        );
                    }

                    if z != 0.0 {
                        state
                            .transform
                            .apply(Affine3A::from_translation(Vec3::new(0.0, 0.0, -z)));
                    }
                }
            }
        }

        drop(pending);
        if drained {
            // keep the allocation for the next frame
            cmd_buffer.commands = draw_commands;
        }

        flush_batch(&mut res, &mut batch, &p_material_handles);
        flush_lines(&mut res, &mut batch);
        draws.pool.end(&mut res.commands);
        batch.batch_pool.end(&mut res.commands);
        *batch_pool = std::mem::take(&mut batch.batch_pool);
        state.recording = batch.recording.take();

        let ambient = LinearRgba::from_vec3(state.ambient);
        res.commands
            .entity(segment)
            .insert(crate::light::ambient(ambient, 1.0));

        // a pass cut short by a mid-frame `background()` is wiped by the next one, so it
        // must not reach the window
        camera.output_mode = if presents && drained {
            CameraOutputMode::Write {
                blend_state: None,
                clear_color: ClearColorConfig::None,
            }
        } else {
            CameraOutputMode::Skip
        };
    }
    caches.end_flush(frame.0);
    res.batch_materials.0.end_flush(frame.0);
}

/// A graphics' passes render through its segment cameras, never its own.
pub(crate) fn activate_cameras(mut cameras: Query<(&mut Camera, Has<Queued>)>) {
    for (mut camera, queued) in cameras.iter_mut() {
        camera.is_active = queued;
    }
}

/// Every queued pass renders in this update.
pub(crate) fn unqueue(
    mut commands: Commands,
    queued: Query<Entity, Or<(With<Queued>, With<crate::graphics::PassCounts>)>>,
) {
    for entity in &queued {
        commands
            .entity(entity)
            .remove::<(Queued, crate::graphics::PassCounts)>();
    }
}

/// Despawns what a segment drew last time before a pass closes into it.
pub fn clear_flush_transients(
    In(segment): In<Entity>,
    mut commands: Commands,
    transients: Query<&FlushTransients>,
) {
    for &entity in transients.get(segment).into_iter().flat_map(|t| t.0.iter()) {
        commands.entity(entity).despawn();
    }
}

/// Draw entities awaiting extraction.
#[derive(Component, Default)]
pub struct Retired;

fn draw_transients(world: &World, graphics: Entity) -> Vec<Entity> {
    world
        .get::<DrawTransients>(graphics)
        .map(|transients| transients.0.clone())
        .unwrap_or_default()
}

pub fn retire_draw_transients(world: &mut World, graphics: Entity) {
    for entity in draw_transients(world, graphics) {
        world
            .entity_mut(entity)
            .remove::<DrawTransient>()
            .insert(Retired);
    }
}

pub fn despawn_retired(mut commands: Commands, retired: Query<Entity, With<Retired>>) {
    for entity in &retired {
        commands.entity(entity).despawn();
    }
}

pub fn share_draw_transients(world: &mut World, graphics: Entity, segment: Entity) {
    let Some(segment_layers) = world.get::<RenderLayers>(segment).cloned() else {
        return;
    };
    for entity in draw_transients(world, graphics) {
        if let Some(mut layers) = world.get_mut::<RenderLayers>(entity) {
            *layers = layers.union(&segment_layers);
        }
    }
}

fn spawn_mesh(
    res: &mut RenderResources,
    batch: &mut BatchState,
    mesh: Mesh,
    z_offset: f32,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    let Some(key) = &batch.material_key else {
        return;
    };

    // the matrix is baked into the vertices
    let transform = Transform::from_xyz(0.0, 0.0, z_offset);

    let mut takes_fill = false;
    let material_handle = match key {
        MaterialKey::Custom {
            entity,
            blend_state,
        } => {
            let Some(untyped) = material_handles.get(*entity).ok() else {
                warn!("Custom material entity {:?} not found", entity);
                return;
            };
            takes_fill = is_custom_shader(&untyped.0) || is_pbr_material(&untyped.0);
            material_variant(res, &untyped, *blend_state, batch.depth, takes_fill)
        }
        _ => {
            let depth_bias = sort_bias(batch.draw_index);
            let desc = MaterialDesc {
                key: key.clone(),
                base_color: None,
                instance_fill: false,
                depth_bias: depth_bias.to_bits(),
                depth: batch.depth,
            };
            let materials = &mut res.materials;
            res.batch_materials
                .0
                .get_or_insert_with(desc, || key.to_material(materials, depth_bias, batch.depth))
        }
    };

    let tag = takes_fill.then_some(WHITE_FILL);
    batch.batch_pool.draw(
        &mut res.commands,
        &mut res.meshes,
        batch.segment,
        &batch.render_layers,
        mesh,
        material_handle,
        tag,
        transform,
    );
}

/// In 2D an opaque draw goes in the blended batch it follows; layers keep the order.
fn joined_key(batch: &BatchState, state: &RenderState, key: MaterialKey) -> MaterialKey {
    // the OPAQUE blend mode keeps its draws out of a blended batch
    if state.three_d
        || state.style.opaque
        || key.is_blended()
        || matches!(key, MaterialKey::Custom { .. })
    {
        return key;
    }
    let blended = key.clone().transparent();
    if batch.material_key.as_ref() == Some(&blended) {
        blended
    } else {
        key
    }
}

fn needs_batch(batch: &BatchState, state: &RenderState, material_key: &MaterialKey) -> bool {
    let material_changed = batch.material_key.as_ref() != Some(material_key);
    let requires_separate_draws = state.style.blend_state.is_some();
    material_changed || requires_separate_draws
}

fn start_batch(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    material_key: MaterialKey,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    flush_batch(res, batch, material_handles);
    batch.material_key = Some(material_key);
    batch.depth = state.depth;
    batch.depth_sort = state.depth_sort;
    batch.current_mesh = Some(empty_mesh());
}

/// A color with its alpha in 0..=1 and no negative channel.
fn in_range(color: Color) -> Color {
    let color = color.with_alpha(color.alpha().clamp(0.0, 1.0));
    let linear = color.to_linear();
    if linear.red < 0.0 || linear.green < 0.0 || linear.blue < 0.0 {
        return LinearRgba::new(
            linear.red.max(0.0),
            linear.green.max(0.0),
            linear.blue.max(0.0),
            linear.alpha,
        )
        .into();
    }
    color
}

/// The angles an arc sweeps, from `start` forwards; `None` when it has no extent.
fn arc_angles(start: f32, stop: f32) -> Option<(f32, f32)> {
    use std::f32::consts::TAU;
    let sweep = stop - start;
    if sweep == 0.0 || !sweep.is_finite() {
        return None;
    }
    // a stop before the start wraps around; more than a turn is one turn
    let sweep = if sweep >= TAU {
        TAU
    } else {
        sweep.rem_euclid(TAU)
    };
    (sweep > 0.0).then_some((start, start + sweep))
}

/// Appends geometry to the batch mesh for `material_key`, baking in the current matrix.
fn batch_write(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    material_key: MaterialKey,
    material_handles: &Query<Ref<MaterialHandle>>,
    write: impl FnOnce(&mut Mesh),
) {
    if let Some(recording) = batch.recording.as_mut() {
        let mesh = &mut recording.mesh;
        let first_vertex = mesh.count_vertices();
        let first_index = mesh.indices().map_or(0, |indices| indices.len());
        write(mesh);
        bake_transform(mesh, first_vertex, first_index, state.transform.current());
        return;
    }
    let material_key = joined_key(batch, state, material_key);
    if needs_batch(batch, state, &material_key) {
        start_batch(res, batch, state, material_key, material_handles);
    }
    let Some(mesh) = batch.current_mesh.as_mut() else {
        return;
    };
    let first_vertex = mesh.count_vertices();
    let first_index = mesh.indices().map_or(0, |indices| indices.len());
    write(mesh);
    bake_transform(mesh, first_vertex, first_index, state.transform.current());
}

fn apply_shape_mode(mode: ShapeMode, a: f32, b: f32, c: f32, d: f32) -> (f32, f32, f32, f32) {
    match mode {
        ShapeMode::Corner => (a, b, c, d),
        ShapeMode::Corners => (a, b, c - a, d - b),
        ShapeMode::Center => (a - c / 2.0, b - d / 2.0, c, d),
        ShapeMode::Radius => (a - c, b - d, c * 2.0, d * 2.0),
    }
}

/// Whether a user material is a custom shader, not a built-in material kind.
fn is_custom_shader(material: &UntypedHandle) -> bool {
    material.type_id() == std::any::TypeId::of::<CustomMaterial>()
}

fn is_pbr_material(material: &UntypedHandle) -> bool {
    material.type_id() == std::any::TypeId::of::<ProcessingExtendedMaterial>()
}

/// The custom material as a draw needs it; the original when nothing differs.
/// `key` under the current blend mode's override, if it has one.
fn styled(state: &RenderState, key: MaterialKey) -> MaterialKey {
    if state.style.opaque {
        key.opaque()
    } else {
        key
    }
}

/// A sketch's material as a draw needs it; the original when nothing differs.
fn material_variant(
    res: &mut RenderResources,
    original: &Ref<MaterialHandle>,
    blend_state: Option<BlendState>,
    depth: Depth,
    instance_fill: bool,
) -> UntypedHandle {
    let edited = original.last_changed();
    let original = &original.0;
    if let Ok(handle) = original.clone().try_typed::<CustomMaterial>() {
        let Some(material) = res.custom_materials.get(&handle) else {
            return original.clone();
        };
        // a material with a blend mode of its own keeps it
        let blend_state = blend_state.filter(|_| material.inherit_blend);
        // its own depth settings may move a solid material to the sorted phase
        let own_depth = material.alpha_mode == AlphaMode::Opaque
            && material.blend_state.is_none()
            && (material.depth_test == Some(false) || material.depth_write == Some(false));
        if blend_state.is_none()
            && material.instance_fill == instance_fill
            && depth == Depth::DEFAULT
            && !own_depth
        {
            return original.clone();
        }
        let key = VariantKey {
            blend_state,
            instance_fill,
            depth,
        };
        let variant = res.custom_variants.get(
            &mut res.custom_materials,
            &handle,
            key,
            edited,
            CustomMaterial::apply_variant,
        );
        return variant.map_or_else(|| original.clone(), Handle::untyped);
    }
    if let Ok(handle) = original.clone().try_typed::<ProcessingExtendedMaterial>() {
        let Some(material) = res.materials.get(&handle) else {
            return original.clone();
        };
        let blend_state = blend_state.filter(|_| material.extension.inherit_blend);
        let extension = &material.extension;
        let own_depth = material.base.alpha_mode == AlphaMode::Opaque
            && (extension.depth_test == Some(false) || extension.depth_write == Some(false));
        if blend_state.is_none()
            && extension.instance_fill == instance_fill
            && depth == Depth::DEFAULT
            && !own_depth
        {
            return original.clone();
        }
        let key = VariantKey {
            blend_state,
            instance_fill,
            depth,
        };
        let variant = res.pbr_variants.get(
            &mut res.materials,
            &handle,
            key,
            edited,
            crate::material::apply_pbr_variant,
        );
        return variant.map_or_else(|| original.clone(), Handle::untyped);
    }
    original.clone()
}

fn material_key_with_color(
    key: &MaterialKey,
    color: Color,
    blend_state: Option<BlendState>,
) -> MaterialKey {
    match key {
        MaterialKey::Color {
            transparent,
            background_image,
            uv_transform,
            ..
        } => MaterialKey::Color {
            // the style's flag says whether its texture has alpha
            transparent: (background_image.is_some() && *transparent) || color.alpha() < 1.0,
            background_image: background_image.clone(),
            uv_transform: *uv_transform,
            blend_state,
        },
        MaterialKey::Pbr { .. } => {
            let mut pbr = key.as_pbr();
            pbr.albedo = color.to_srgba().to_u8_array();
            pbr.blend_state = blend_state;
            pbr.into()
        }
        MaterialKey::Custom { entity, .. } => MaterialKey::Custom {
            entity: *entity,
            blend_state,
        },
    }
}

/// new `ParticlesMaterial` per call; not cached because per-frame alloc is cheap.
fn particles_fill_material(
    res: &mut RenderResources,
    buf_entity: Entity,
    key: &MaterialKey,
    depth: Depth,
) -> Option<bevy::asset::UntypedHandle> {
    use crate::particles::material::{ParticlesExtension, ParticlesMaterial};

    let buf = res.particle_buffers.get(buf_entity).ok()?;
    // lit or unlit like any other draw; the buffer supplies the per-particle color
    let base = match key {
        MaterialKey::Custom { .. } => StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.4,
            metallic: 0.0,
            cull_mode: None,
            ..Default::default()
        },
        key => key.to_standard_material(depth),
    };
    let handle = res.particles_materials.add(ParticlesMaterial {
        base,
        extension: ParticlesExtension {
            colors: Some(buf.handle.clone()),
            emissive_colors: None,
        },
    });
    Some(handle.untyped())
}

/// The style a vertex is added with.
fn vertex_style(state: &RenderState, uv: Option<Vec2>) -> VertexStyle {
    let style = &state.style;
    // only a texture the current material still has counts
    let texture_size = style
        .texture_size
        .filter(|_| style.material_key.has_texture());
    let fill = if style.material_key.has_texture() {
        // a textured vertex takes the tint, not the fill
        style.tint_color.unwrap_or(Color::WHITE)
    } else {
        style.fill.color().unwrap_or(Color::NONE)
    };
    let uv = uv.map(|uv| match (state.texture_mode, texture_size) {
        (TextureMode::Image, Some(size)) if size.cmpgt(Vec2::ZERO).all() => uv / size,
        _ => uv,
    });
    VertexStyle {
        fill,
        stroke: style.stroke_color.unwrap_or(Color::NONE),
        weight: match style.stroke_color {
            Some(_) => style.stroke_weight,
            None => 0.0,
        },
        normal: state.shape_normal,
        uv,
    }
}

/// The material key for vertex-colored geometry; `None` without colors.
fn material_key_with_colors(state: &RenderState, colors: &[Color]) -> Option<MaterialKey> {
    if colors.is_empty() {
        return None;
    }
    // vertex colors carry the color
    let key = material_key_with_color(&state.material_key(), Color::WHITE, state.style.blend_state);
    let key = if colors.iter().any(|color| color.alpha() < 1.0) {
        key.transparent()
    } else {
        key
    };
    Some(styled(state, key))
}

fn material_key_with_fill(state: &RenderState) -> MaterialKey {
    let color = state.style.fill.color().unwrap_or(Color::WHITE);
    let key = material_key_with_color(&state.material_key(), color, state.style.blend_state);
    styled(state, key)
}

fn add_fill(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    tessellate: impl FnOnce(&mut Mesh, Color),
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    let Some(color) = state.style.fill.color() else {
        return;
    };
    let Some(material_key) = material_key_with_colors(state, &[color]) else {
        return;
    };

    batch_write(res, batch, state, material_key, material_handles, |mesh| {
        tessellate(mesh, color)
    });
}

/// Strokes a primitive: a ribbon in its plane in 2D mode, camera-facing segments in 3D mode.
fn add_stroke(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    tessellate: impl FnOnce(&mut dyn PathSink, Color, f32),
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    if state.three_d {
        if let Some((color, weight)) = state.style.stroke() {
            tessellate(
                line_batch(res, batch, state, material_handles),
                color,
                weight,
            );
        }
        return;
    }
    let weight = state.style.stroke_weight;
    add_stroke_weighted(
        res,
        batch,
        state,
        weight,
        |mesh, color, weight| tessellate(mesh, color, weight),
        material_handles,
    );
}

/// A stroke in the current stroke color at `stroke_weight`; a weight of zero draws nothing.
fn add_stroke_weighted(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    stroke_weight: f32,
    tessellate: impl FnOnce(&mut Mesh, Color, f32),
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    let Some(color) = state.style.stroke_color else {
        return;
    };
    // a zero-width stroke tessellates to NaN vertices, which cull the whole batch
    if stroke_weight <= 0.0 || stroke_weight.is_nan() {
        return;
    }
    let Some(material_key) = material_key_with_colors(state, &[color]) else {
        return;
    };

    batch_write(res, batch, state, material_key, material_handles, |mesh| {
        tessellate(mesh, color, stroke_weight)
    });
}

/// How much a matrix scales lengths: the cube root of its volume scale.
fn matrix_scale(transform: Affine3A) -> f32 {
    transform.matrix3.determinant().abs().cbrt()
}

/// The line mesh strokes are appended to under the current matrix.
fn line_batch<'a>(
    res: &mut RenderResources,
    batch: &'a mut BatchState,
    state: &RenderState,
    material_handles: &Query<Ref<MaterialHandle>>,
) -> &'a mut LineMesh {
    let transform = state.transform.current();
    let blend_state = state.style.blend_state;
    let opaque = state.style.opaque;
    let perspective = state.stroke_perspective;
    let depth = state.depth;
    if batch.lines.as_ref().is_some_and(|lines| {
        lines.blend_state != blend_state
            || lines.opaque != opaque
            || lines.perspective != perspective
            || lines.depth != depth
    }) {
        flush_lines(res, batch);
    }
    let pixel_density = res
        .canvas_sizes
        .get(batch.graphics_entity)
        .ok()
        .and_then(|(graphics, logical)| {
            logical.map(|size| graphics.size.width as f32 / size.0.max(1) as f32)
        })
        .unwrap_or(1.0);
    // without depth, a stroke stays over the surfaces drawn before it
    if depth.sorted() && batch.recording.is_none() {
        flush_mesh(res, batch, material_handles);
    }
    if let Some(recording) = batch.recording.as_mut() {
        // a recorded stroke keeps its own alpha; the draw decides how it blends
        let lines = recording
            .lines
            .get_or_insert_with(|| LineMesh::new(pixel_density, recording.perspective, false));
        lines.set_transform(transform, matrix_scale(transform));
        return lines;
    }
    let lines = batch.lines.get_or_insert_with(|| LineBatch {
        // without depth, one mesh keeps the strokes in the order they were drawn
        mesh: LineMesh::new(pixel_density, perspective, opaque || depth.sorted()),
        blend_state,
        opaque,
        perspective,
        depth,
    });
    lines.mesh.set_transform(transform, matrix_scale(transform));
    &mut lines.mesh
}

/// Spawns the accumulated strokes.
fn flush_lines(res: &mut RenderResources, batch: &mut BatchState) {
    let Some(lines) = batch.lines.take() else {
        return;
    };
    if lines.mesh.is_empty() {
        return;
    }
    // layered at flush, above the fills batched so far
    let transform = Transform::from_xyz(0.0, 0.0, layer_z(batch.draw_index));
    batch.draw_index += 1;

    let (opaque, blended) = lines.mesh.build();
    let materials = if lines.blend_state.is_none() && lines.depth == Depth::DEFAULT {
        [
            res.line_materials.get(false, lines.perspective),
            res.line_materials.get(true, lines.perspective),
        ]
    } else {
        // a blend mode or depth state applies to every segment
        let material = res.line_material_assets.add(LineMaterial::new(
            true,
            lines.blend_state,
            lines.perspective,
            lines.depth,
        ));
        [material.clone(), material]
    };
    for (mesh, material) in [opaque, blended].into_iter().zip(materials) {
        let Some(mesh) = mesh else {
            continue;
        };
        res.commands.spawn((
            Mesh3d(res.meshes.add(mesh)),
            MeshMaterial3d(material),
            transform,
            FlushTransient(batch.segment),
            batch.render_layers.clone(),
            bevy::light::NotShadowCaster,
            // the bounds of the endpoints leave out the stroke's width
            NoFrustumCulling,
        ));
    }
}

/// Nothing to draw; the mesh allocator also rejects a zero-size mesh.
fn mesh_is_empty(mesh: &Mesh) -> bool {
    mesh.count_vertices() == 0 || mesh.indices().is_some_and(|indices| indices.is_empty())
}

/// Spawns what was batched so far, before a draw that must come after it.
fn flush_batch(
    res: &mut RenderResources,
    batch: &mut BatchState,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    flush_mesh(res, batch, material_handles);
    // strokes drawn without depth stay under what follows them
    if batch
        .lines
        .as_ref()
        .is_some_and(|lines| lines.depth.sorted())
    {
        flush_lines(res, batch);
    }
}

fn flush_mesh(
    res: &mut RenderResources,
    batch: &mut BatchState,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    if let Some(mut mesh) = batch.current_mesh.take()
        && !mesh_is_empty(&mesh)
    {
        let sorted_phase = batch.depth.sorted()
            || batch.material_key.as_ref().is_some_and(|key| match key {
                // a sketch's material decides its own blending
                MaterialKey::Custom { .. } => true,
                key => key.is_blended(),
            });
        if batch.depth_sort && sorted_phase {
            sort_triangles(&mut mesh, batch.forward);
        }
        let z_offset = layer_z(batch.draw_index);
        spawn_mesh(res, batch, mesh, z_offset, material_handles);
        batch.draw_index += 1;
    }
    batch.material_key = None;
}

/// The pool and caches mesh draws go through.
struct MeshDraws<'a> {
    pool: &'a mut DrawPool,
    caches: &'a mut DrawCaches,
    /// whether a fill may be rounded to 8-bit sRGB to ride in the instance
    quantize_fill: bool,
}

/// Draws a primitive as a shared unit mesh scaled to `size`.
#[allow(clippy::too_many_arguments)]
fn add_shape3d(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    draws: &mut MeshDraws,
    key: ShapeKey,
    size: Vec3,
    build: impl FnOnce(bool) -> Mesh,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    // a zero or non-finite size cannot scale a unit mesh
    let scalable = size.is_finite() && size.cmpne(Vec3::ZERO).all();
    let (mesh, local) = if scalable {
        let mesh = draws
            .caches
            .shapes
            .get_or_insert_with(key, || res.meshes.add(build(true)));
        (mesh, Some(Transform::from_scale(size)))
    } else {
        (res.meshes.add(build(false)), None)
    };
    draw_mesh3d(
        res,
        batch,
        state,
        draws,
        Mesh3dDraw {
            mesh,
            translucent: false,
            local,
            paint: MeshPaint::Surface {
                edges: Some(WireframeTopology::Quads),
            },
            hairline: false,
            layered: false,
        },
        material_handles,
    );
}

struct Mesh3dDraw {
    mesh: Handle<Mesh>,
    /// blend even with an opaque fill (translucent vertex colors)
    translucent: bool,
    /// applied under the current matrix
    local: Option<Transform>,
    paint: MeshPaint,
    /// the wide wireframe pass only draws triangle lists, so a strip is stroked one pixel wide
    hairline: bool,
    /// the mesh's z is the draw layer of each of its paths, which a scale must not stretch
    layered: bool,
}

/// How the current style colors a mesh.
enum MeshPaint {
    /// fill colors the surface, stroke draws these edges
    Surface { edges: Option<WireframeTopology> },
    /// lines and points take the stroke color
    Lines,
    /// stroke triangles in the stroke color
    Strokes,
    /// its own colors whatever the style: the fills and strokes of a styled SVG
    Own,
}

/// A white opaque fill as a mesh tag.
const WHITE_FILL: u32 = u32::MAX;

/// A fill as a mesh tag: sRGB8 RGBA with red in the low byte.
fn pack_fill(fill: Color) -> u32 {
    u32::from_le_bytes(fill.to_srgba().to_u8_array())
}

/// The fill as a mesh tag, if 8-bit sRGB can carry it.
fn fill_tag(fill: Color, quantize: bool) -> Option<u32> {
    let srgba = fill.to_srgba();
    let components = srgba.to_f32_array();
    if components.iter().any(|c| !(0.0..=1.0).contains(c)) {
        return None;
    }
    let bytes = srgba.to_u8_array();
    let exact = components
        .iter()
        .zip(bytes)
        .all(|(c, b)| (c - b as f32 / 255.0).abs() < 1e-4);
    (exact || quantize).then(|| pack_fill(fill))
}

/// A copy of the mesh with the fill multiplied into its vertex colors.
fn mesh_with_fill(mesh: &Mesh, fill: Color) -> Mesh {
    let fill = fill.to_linear().to_f32_array();
    let mut mesh = mesh.clone();
    match mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colors)) => {
            for color in colors {
                for (channel, fill) in color.iter_mut().zip(fill) {
                    *channel *= fill;
                }
            }
        }
        _ => {
            let colors = vec![fill; mesh.count_vertices()];
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
    }
    mesh
}

/// The key and mesh tag for a fill carried per instance as 8-bit sRGB, if it can be.
fn instance_fill(key: MaterialKey, fill: Color, quantize: bool) -> (MaterialKey, Option<u32>) {
    let Some(tag) = fill_tag(fill, quantize) else {
        return (key, None);
    };
    match key {
        MaterialKey::Color { .. } => (key, Some(tag)),
        MaterialKey::Pbr { .. } => {
            let mut pbr = key.as_pbr();
            // the tag carries the alpha that chose the phase
            pbr.transparent |= pbr.albedo[3] < 255;
            pbr.albedo = [255; 4];
            (pbr.into(), Some(tag))
        }
        MaterialKey::Custom { .. } => (key, None),
    }
}

/// Draws a mesh colored by the current fill and stroke.
fn draw_mesh3d(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    draws: &mut MeshDraws,
    draw: Mesh3dDraw,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    if batch.recording.is_some() {
        record_mesh3d(res, batch, state, &draw, material_handles);
        return;
    }
    flush_batch(res, batch, material_handles);

    if res.meshes.get(&draw.mesh).is_some_and(mesh_is_empty) {
        return;
    }
    let mut mesh = draw.mesh;

    let (color, stroke) = match draw.paint {
        MeshPaint::Surface { edges } => {
            let color = match state.style.fill {
                Fill::None => None,
                Fill::Color(color) => Some(color),
                Fill::Buffer(_) => Some(Color::WHITE),
            };
            (color, edges.zip(state.style.stroke()))
        }
        MeshPaint::Lines => (state.style.stroke().map(|(color, _)| color), None),
        MeshPaint::Own => (Some(Color::WHITE), None),
        MeshPaint::Strokes => (state.style.stroke().map(|(color, _)| color), None),
    };
    if color.is_none() && stroke.is_none() {
        return;
    }

    let (material, tag) = match color {
        None => (None, None),
        Some(color) => match &state.material_key() {
            MaterialKey::Custom { entity, .. } => {
                let Some(untyped) = material_handles.get(*entity).ok() else {
                    warn!("Custom material entity {:?} not found", entity);
                    return;
                };
                // a particle material reads its tag as a particle index, not a fill
                let takes_fill = is_custom_shader(&untyped.0) || is_pbr_material(&untyped.0);
                let material = material_variant(
                    res,
                    &untyped,
                    state.style.blend_state,
                    state.depth,
                    takes_fill,
                );
                let lines = matches!(draw.paint, MeshPaint::Lines);
                let tag = if !takes_fill {
                    None
                } else if lines && is_pbr_material(&untyped.0) {
                    // the stroke decides whether lines draw; the material colors them
                    Some(WHITE_FILL)
                } else if let Some(tag) = fill_tag(color, draws.quantize_fill) {
                    Some(tag)
                } else {
                    // a fill 8-bit sRGB cannot carry is baked into the vertex colors
                    if let Some(filled) = res.meshes.get(&mesh).map(|m| mesh_with_fill(m, color)) {
                        mesh = res.meshes.add(filled);
                    }
                    Some(WHITE_FILL)
                };
                (Some(material), tag)
            }
            style_key => {
                let mut key = material_key_with_color(style_key, color, state.style.blend_state);
                if draw.translucent {
                    key = key.transparent();
                }
                let (key, tag) = instance_fill(key, color, draws.quantize_fill);
                let key = styled(state, key);
                // an unlit fill the tag cannot carry goes in the material
                let base_color = match (&key, tag) {
                    (MaterialKey::Color { .. }, None) => Some(color),
                    _ => None,
                };
                // only blended draws need a sort bias
                let depth = state.depth;
                let depth_bias = if key.is_blended() || depth.sorted() {
                    sort_bias(batch.draw_index)
                } else {
                    0.0
                };
                let desc = MaterialDesc {
                    key: key.clone(),
                    base_color: base_color.map(|c| c.to_linear().to_f32_array().map(f32::to_bits)),
                    instance_fill: tag.is_some(),
                    depth_bias: depth_bias.to_bits(),
                    depth,
                };
                let materials = &mut res.materials;
                let material = draws.caches.materials.get_or_insert_with(desc, || {
                    let mut base = key.to_standard_material(depth);
                    if let Some(base_color) = base_color {
                        base.base_color = base_color;
                    }
                    base.depth_bias = depth_bias;
                    materials
                        .add(ProcessingExtendedMaterial {
                            base,
                            extension: ProcessingMaterial {
                                instance_fill: tag.is_some(),
                                ..key.extension(depth)
                            },
                        })
                        .untyped()
                });
                (Some(material), tag)
            }
        },
    };

    let wireframe = stroke.map(|(topology, (color, weight))| {
        let line_width = if draw.hairline { 1.0 } else { weight };
        let depth = state.depth;
        let key = WireframeKey {
            color: color.to_linear().to_f32_array().map(f32::to_bits),
            width: line_width.to_bits(),
            topology,
            depth,
        };
        let materials = &mut res.wireframe_materials;
        draws.caches.wireframes.get_or_insert_with(key, || {
            materials.add(WireframeMaterial {
                color,
                line_width,
                topology,
                xray_mode: !depth.test,
                depth_write: depth.write,
            })
        })
    });

    let mut transform = state.transform.to_bevy_transform();
    if let Some(local) = draw.local {
        transform = Transform::from_matrix(transform.to_matrix() * local.to_matrix());
    }
    if draw.layered {
        transform.scale.z = 1.0;
    }
    transform.translation.z += layer_z(batch.draw_index);

    draws.pool.draw(
        &mut res.commands,
        batch.segment,
        PooledDraw {
            mesh,
            material,
            tag,
            wireframe,
            transform,
        },
    );

    batch.draw_index += 1;
}

/// The matrix a mesh draw is placed with: the current one, then the draw's own.
fn draw_matrix(state: &RenderState, local: Option<Transform>) -> Affine3A {
    match local {
        Some(local) => state.transform.current() * local.compute_affine(),
        None => state.transform.current(),
    }
}

/// Stores a mesh draw in the geometry being recorded: its surface in the fill, its edges as strokes.
fn record_mesh3d(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    draw: &Mesh3dDraw,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    let Some(source) = res.meshes.get(&draw.mesh) else {
        return;
    };
    let Some(VertexAttributeValues::Float32x3(positions)) =
        source.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let positions = positions.clone();
    let count = positions.len();
    let indices: Vec<u32> = match source.indices() {
        Some(indices) => indices.iter().map(|i| i as u32).collect(),
        None => (0..count as u32).collect(),
    };
    // an index past the vertices names nothing
    let known = |index: &u32| (*index as usize) < count;
    let topology = source.primitive_topology();
    let matrix = draw_matrix(state, draw.local);
    let stroke = state.style.stroke();

    let triangles: Vec<[u32; 3]> = match topology {
        PrimitiveTopology::TriangleList => indices.as_chunks::<3>().0.to_vec(),
        PrimitiveTopology::TriangleStrip => indices
            .windows(3)
            .enumerate()
            .map(|(i, w)| match i % 2 {
                0 => [w[0], w[1], w[2]],
                _ => [w[1], w[0], w[2]],
            })
            .collect(),
        _ => Vec::new(),
    };
    let triangles: Vec<[u32; 3]> = triangles
        .into_iter()
        .filter(|triangle| triangle.iter().all(known))
        .collect();

    let tint = match draw.paint {
        MeshPaint::Surface { .. } => state.style.fill.color(),
        MeshPaint::Own => Some(Color::WHITE),
        MeshPaint::Strokes => state.style.stroke().map(|(color, _)| color),
        MeshPaint::Lines => None,
    };
    if let Some(fill) = tint
        && !triangles.is_empty()
    {
        let fill = fill.to_linear().to_f32_array();
        let colors: Vec<[f32; 4]> = match source.attribute(Mesh::ATTRIBUTE_COLOR) {
            Some(VertexAttributeValues::Float32x4(colors)) => colors
                .iter()
                .map(|color| std::array::from_fn(|i| color[i] * fill[i]))
                .collect(),
            _ => vec![fill; count],
        };
        let normals = match source.attribute(Mesh::ATTRIBUTE_NORMAL) {
            Some(VertexAttributeValues::Float32x3(normals)) => normals.clone(),
            _ => vec![[0.0, 0.0, 1.0]; count],
        };
        let uvs = match source.attribute(Mesh::ATTRIBUTE_UV_0) {
            Some(VertexAttributeValues::Float32x2(uvs)) => uvs.clone(),
            _ => vec![[0.0, 0.0]; count],
        };
        let Some(recording) = batch.recording.as_mut() else {
            return;
        };
        let mesh = &mut recording.mesh;
        let first_vertex = mesh.count_vertices();
        let first_index = mesh.indices().map_or(0, |indices| indices.len());
        extend_attribute(mesh, Mesh::ATTRIBUTE_POSITION, &positions);
        extend_attribute(mesh, Mesh::ATTRIBUTE_NORMAL, &normals);
        extend_attribute(mesh, Mesh::ATTRIBUTE_COLOR, &colors);
        extend_attribute(mesh, Mesh::ATTRIBUTE_UV_0, &uvs);
        if let Some(bevy::mesh::Indices::U32(target)) = mesh.indices_mut() {
            target.extend(triangles.iter().flatten().map(|i| first_vertex as u32 + i));
        }
        bake_transform(mesh, first_vertex, first_index, matrix);
    }

    let Some((color, weight)) = stroke else {
        return;
    };
    let edges: Vec<[u32; 2]> = match (&draw.paint, topology) {
        (MeshPaint::Surface { edges: Some(edges) }, _) => {
            surface_edges(&triangles, *edges == WireframeTopology::Quads)
        }
        (MeshPaint::Surface { edges: None } | MeshPaint::Strokes | MeshPaint::Own, _) => Vec::new(),
        (MeshPaint::Lines, PrimitiveTopology::LineList) => indices.as_chunks::<2>().0.to_vec(),
        (MeshPaint::Lines, PrimitiveTopology::LineStrip) => {
            indices.windows(2).map(|w| [w[0], w[1]]).collect()
        }
        (MeshPaint::Lines, PrimitiveTopology::PointList) => {
            indices.iter().map(|&i| [i, i]).collect()
        }
        (MeshPaint::Lines, _) => Vec::new(),
    };
    if edges.is_empty() {
        return;
    }
    // a primitive's own size places its edges without widening them
    let weight_scale = matrix_scale(state.transform.current());
    let lines = line_batch(res, batch, state, material_handles);
    lines.set_transform(matrix, weight_scale);
    let end = |index: u32| LineEnd {
        position: Vec3::from(positions[index as usize]),
        color,
        weight,
    };
    for [a, b] in edges.into_iter().filter(|edge| edge.iter().all(known)) {
        lines.segment(end(a), end(b));
    }
}

fn extend_attribute<T: Copy>(
    mesh: &mut Mesh,
    attribute: bevy::mesh::MeshVertexAttribute,
    values: &[T],
) where
    VertexAttributeValues: ExtendValues<T>,
{
    if let Some(target) = mesh.attribute_mut(attribute) {
        target.extend_values(values);
    }
}

trait ExtendValues<T> {
    fn extend_values(&mut self, values: &[T]);
}

impl ExtendValues<[f32; 2]> for VertexAttributeValues {
    fn extend_values(&mut self, values: &[[f32; 2]]) {
        if let VertexAttributeValues::Float32x2(target) = self {
            target.extend_from_slice(values);
        }
    }
}

impl ExtendValues<[f32; 3]> for VertexAttributeValues {
    fn extend_values(&mut self, values: &[[f32; 3]]) {
        if let VertexAttributeValues::Float32x3(target) = self {
            target.extend_from_slice(values);
        }
    }
}

impl ExtendValues<[f32; 4]> for VertexAttributeValues {
    fn extend_values(&mut self, values: &[[f32; 4]]) {
        if let VertexAttributeValues::Float32x4(target) = self {
            target.extend_from_slice(values);
        }
    }
}

/// The edges of a triangle mesh, each once; with `quads` the edge two paired triangles share is left out.
fn surface_edges(triangles: &[[u32; 3]], quads: bool) -> Vec<[u32; 2]> {
    let ordered = |a: u32, b: u32| if a < b { [a, b] } else { [b, a] };
    let sides = |t: &[u32; 3]| {
        [
            ordered(t[0], t[1]),
            ordered(t[1], t[2]),
            ordered(t[2], t[0]),
        ]
    };
    let mut seen = bevy::platform::collections::HashSet::new();
    let mut edges = Vec::new();
    let mut add = |edge: [u32; 2]| {
        if seen.insert(edge) {
            edges.push(edge);
        }
    };
    if !quads {
        triangles.iter().flat_map(sides).for_each(&mut add);
        return edges;
    }
    let (pairs, rest) = triangles.as_chunks::<2>();
    for [first, second] in pairs {
        let (first, second) = (sides(first), sides(second));
        for edge in first {
            if !second.contains(&edge) {
                add(edge);
            }
        }
        for edge in second {
            if !first.contains(&edge) {
                add(edge);
            }
        }
    }
    rest.iter().flat_map(sides).for_each(&mut add);
    edges
}

/// Writes a finished recording into its geometry.
fn finish_recording(
    res: &mut RenderResources,
    recording: Recording,
    geometries: &Query<(&Geometry, Option<&GltfNodeTransform>)>,
) {
    let Ok((geometry, _)) = geometries.get(recording.geometry) else {
        warn!(
            "Could not find Geometry for entity {:?}",
            recording.geometry
        );
        return;
    };
    let translucent = match recording.mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colors)) => colors.iter().any(|c| c[3] < 1.0),
        _ => false,
    };
    // a new mesh, so passes that already drew the geometry keep what they drew
    let handle = res.meshes.add(recording.mesh);
    let default_layout = geometry.layout;
    let perspective = recording.perspective;
    let lines = recording
        .lines
        .filter(|lines| !lines.is_empty())
        .map(|lines| {
            let (opaque, blended) = lines.build();
            RecordedLines {
                opaque: opaque.map(|mesh| res.meshes.add(mesh)),
                blended: blended.map(|mesh| res.meshes.add(mesh)),
                perspective,
            }
        });
    res.commands
        .entity(recording.geometry)
        .queue(move |mut entity: EntityWorldMut| {
            let layout = entity.world_scope(|world| recorded_layout(world, default_layout));
            if let Some(mut geometry) = entity.get_mut::<Geometry>() {
                geometry.handle = handle;
                geometry.layout = layout;
                geometry.topology = Topology::TriangleList;
                geometry.size = None;
                geometry.translucent = translucent;
                // the recorded strokes are the outline
                geometry.edges = Edges::None;
                geometry.lines = lines;
                geometry.strokes = None;
                geometry.layers = 1;
                geometry.unpainted = None;
            }
            entity.world_scope(crate::access::dependencies_changed);
        });
}

/// The layout of a recorded mesh: `current` if it already is one, or a new one.
fn recorded_layout(world: &mut World, current: Entity) -> Entity {
    let builtins = world.resource::<BuiltinAttributes>();
    let attributes = vec![
        builtins.position,
        builtins.normal,
        builtins.color,
        builtins.uv,
    ];
    let unchanged = world
        .get::<VertexLayout>(current)
        .is_some_and(|layout| layout.attributes() == attributes);
    if unchanged {
        return current;
    }
    world.spawn(VertexLayout::with_attributes(attributes)).id()
}

/// Draws a geometry's recorded strokes under the current matrix, or stores them when recording.
fn draw_recorded_lines(
    res: &mut RenderResources,
    batch: &mut BatchState,
    state: &RenderState,
    lines: &RecordedLines,
    local: Option<Transform>,
    material_handles: &Query<Ref<MaterialHandle>>,
) {
    let matrix = draw_matrix(state, local);
    if batch.recording.is_some() {
        let sources = [(&lines.opaque, false), (&lines.blended, true)];
        let meshes: Vec<(Mesh, bool)> = sources
            .into_iter()
            .filter_map(|(handle, blended)| {
                let mesh = res.meshes.get(handle.as_ref()?)?.clone();
                Some((mesh, blended))
            })
            .collect();
        let target = line_batch(res, batch, state, material_handles);
        target.set_transform(matrix, 1.0);
        for (mesh, blended) in meshes {
            target.append(&mesh, blended);
        }
        return;
    }
    let mut transform = Transform::from_matrix(Mat4::from(matrix));
    transform.translation.z += layer_z(batch.draw_index);
    batch.draw_index += 1;
    let blend_state = state.style.blend_state;
    let depth = state.depth;
    let materials = if blend_state.is_none() && depth == Depth::DEFAULT {
        [
            res.line_materials.get(false, lines.perspective),
            res.line_materials.get(true, lines.perspective),
        ]
    } else {
        let material = res.line_material_assets.add(LineMaterial::new(
            true,
            blend_state,
            lines.perspective,
            depth,
        ));
        [material.clone(), material]
    };
    for (mesh, material) in [&lines.opaque, &lines.blended].into_iter().zip(materials) {
        let Some(mesh) = mesh else {
            continue;
        };
        res.commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material),
            transform,
            FlushTransient(batch.segment),
            batch.render_layers.clone(),
            bevy::light::NotShadowCaster,
            NoFrustumCulling,
        ));
    }
}

/// Each draw gets its own world-z layer, growing toward the default camera
fn layer_z(draw_index: u32) -> f32 {
    draw_index as f32 * BATCH_INDEX_STEP
}

/// Tiebreak for the blended phase's depth sort
fn sort_bias(draw_index: u32) -> f32 {
    draw_index as f32 * 1e-6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color_key(texture: bool, transparent: bool) -> MaterialKey {
        MaterialKey::Color {
            transparent,
            background_image: texture.then(Handle::default),
            uv_transform: Affine2::IDENTITY,
            blend_state: None,
        }
    }

    fn is_transparent(key: &MaterialKey) -> bool {
        matches!(
            key,
            MaterialKey::Color {
                transparent: true,
                ..
            }
        )
    }

    fn emissive_of(color: Color) -> LinearRgba {
        let key: MaterialKey = material::PbrFields {
            emissive: emissive_radiance(color),
            ..default()
        }
        .into();
        key.to_standard_material(Depth::default()).emissive
    }

    #[test]
    fn emissive_keeps_values_brighter_than_white() {
        let emissive = emissive_of(Color::linear_rgb(4.0, 2.0, 0.5));
        assert_eq!(
            [emissive.red, emissive.green, emissive.blue],
            [4.0, 2.0, 0.5]
        );
    }

    #[test]
    fn emissive_decodes_the_color() {
        let emissive = emissive_of(Color::srgb(0.5, 0.5, 0.5));
        assert!((emissive.red - 0.214).abs() < 0.001);
    }

    #[test]
    fn emissive_is_never_negative_nan_or_infinite() {
        let emissive = emissive_of(Color::linear_rgb(-1.0, f32::NAN, -0.0));
        assert_eq!(
            [emissive.red, emissive.green, emissive.blue].map(f32::to_bits),
            [0.0f32; 3].map(f32::to_bits)
        );
        let emissive = emissive_of(Color::linear_rgb(f32::INFINITY, 2.0, 0.0));
        assert_eq!(emissive.to_f32_array_no_alpha(), [f32::MAX, 2.0, 0.0]);
    }

    fn batch_of(key: MaterialKey) -> BatchState {
        let mut batch = BatchState::new(
            Entity::PLACEHOLDER,
            Entity::PLACEHOLDER,
            RenderLayers::default(),
            Vec3::NEG_Z,
        );
        batch.material_key = Some(key);
        batch
    }

    #[test]
    fn an_opaque_draw_joins_the_blended_batch_before_it() {
        let state = RenderState::default();
        let joined = joined_key(
            &batch_of(color_key(false, true)),
            &state,
            color_key(false, false),
        );
        assert!(is_transparent(&joined));
    }

    #[test]
    fn an_opaque_draw_keeps_its_own_batch_otherwise() {
        let mut state = RenderState::default();
        let textured = joined_key(
            &batch_of(color_key(true, true)),
            &state,
            color_key(false, false),
        );
        assert!(!is_transparent(&textured), "another material");
        let first = joined_key(
            &batch_of(color_key(false, false)),
            &state,
            color_key(false, false),
        );
        assert!(!is_transparent(&first), "an opaque batch");
        state.style.opaque = true;
        let solid = joined_key(
            &batch_of(color_key(false, true)),
            &state,
            color_key(false, false),
        );
        assert!(!is_transparent(&solid), "the OPAQUE blend mode");
        state.style.opaque = false;
        state.three_d = true;
        let in_space = joined_key(
            &batch_of(color_key(false, true)),
            &state,
            color_key(false, false),
        );
        assert!(!is_transparent(&in_space), "depth orders draws in 3D");
    }

    #[test]
    fn a_texture_with_alpha_stays_transparent_under_an_opaque_color() {
        let key = material_key_with_color(&color_key(true, true), Color::WHITE, None);
        assert!(is_transparent(&key));
    }

    #[test]
    fn an_opaque_texture_takes_its_transparency_from_the_color() {
        let style = color_key(true, false);
        assert!(!is_transparent(&material_key_with_color(
            &style,
            Color::WHITE,
            None
        )));
        let faded = Color::srgba(1.0, 1.0, 1.0, 0.5);
        assert!(is_transparent(&material_key_with_color(
            &style, faded, None
        )));
    }

    #[test]
    fn the_flag_means_nothing_without_a_texture() {
        let key = material_key_with_color(&color_key(false, true), Color::WHITE, None);
        assert!(!is_transparent(&key));
    }
}

#[cfg(test)]
mod recording_tests {
    use super::*;

    #[test]
    fn a_quad_keeps_its_outline_and_drops_its_diagonal() {
        let triangles = [[0, 1, 2], [0, 2, 3]];
        let mut quad = surface_edges(&triangles, true);
        quad.sort();
        assert_eq!(quad, [[0, 1], [0, 3], [1, 2], [2, 3]]);
        assert_eq!(surface_edges(&triangles, false).len(), 5);
    }

    #[test]
    fn a_shared_edge_is_listed_once() {
        let triangles = [[0, 1, 2], [0, 2, 3], [3, 2, 4], [3, 4, 5]];
        assert_eq!(surface_edges(&triangles, true).len(), 7);
    }
}
