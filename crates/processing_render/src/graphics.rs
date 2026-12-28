use bevy::{
    camera::{
        CameraMainTexture, CameraMainTextureUsages, CameraOutputMode, CameraProjection,
        ClearColorConfig, Hdr, ImageRenderTarget, MainTexture, MsaaWriteback, Projection,
        RenderTarget, visibility::RenderLayers,
    },
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    ecs::entity::EntityHashMap,
    ecs::query::QueryEntityError,
    light::cluster::ClusterConfig,
    math::{Mat4, Vec3A, Vec4},
    post_process::bloom::Bloom,
    prelude::*,
    render::{
        RenderApp,
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{
            CommandEncoderDescriptor, Extent3d, MapMode, Origin3d, PollType, TexelCopyBufferInfo,
            TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureFormat, TextureUsages,
        },
        renderer::{RenderDevice, RenderQueue},
        view::{Msaa, ViewTarget},
    },
    window::WindowRef,
};

use crate::{
    image::{Image, create_readback_buffer, pixel_size, pixels_to_bytes},
    render::{
        BATCH_INDEX_STEP, DrawTransients, RenderState,
        command::{CommandBuffer, DrawCommand},
        filter,
    },
    surface::Surface,
};
use processing_core::error::{ProcessingError, Result};

pub const DEFAULT_CLEAR_COLOR: Color = Color::srgba_u8(208, 208, 208, 255);

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RenderLayersManager>()
            .add_plugins(ExtractComponentPlugin::<GraphicsView>::default())
            .add_plugins(ExtractComponentPlugin::<GraphicsPatches>::default())
            .add_systems(
                PostUpdate,
                (
                    sync_to_surface,
                    cluster_view_range
                        .before(bevy::light::SimulationLightSystems::AssignLightsToClusters),
                ),
            );
    }

    fn finish(&self, app: &mut App) {
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(
                bevy::core_pipeline::Core3d,
                apply_graphics_patches
                    .before(crate::image::blit_background)
                    .before(bevy::core_pipeline::Core3dSystems::Prepass)
                    .before(bevy::post_process::msaa_writeback::msaa_writeback),
            );
        }
    }
}

/// Pending pixel writes applied at the start of a segment's pass.
#[derive(Component, Clone, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct GraphicsPatches {
    patches: Vec<(URect, Vec<u8>)>,
    px_size: u32,
}

fn apply_graphics_patches(
    view: bevy::render::renderer::ViewQuery<(&ViewTarget, &GraphicsPatches)>,
    render_device: Res<RenderDevice>,
    mut render_context: bevy::render::renderer::RenderContext,
) {
    let (target, patches) = view.into_inner();
    if patches.patches.is_empty() {
        return;
    }
    let texture = target.main_texture().clone();
    encode_patches(
        &render_device,
        render_context.command_encoder(),
        &texture,
        &patches.patches,
        patches.px_size,
    );
}

/// Copies pixel patches into `texture` in order, through one staging buffer.
fn encode_patches(
    render_device: &RenderDevice,
    encoder: &mut bevy::render::render_resource::CommandEncoder,
    texture: &Texture,
    patches: &[(URect, Vec<u8>)],
    px_size: u32,
) {
    let mut staging = Vec::new();
    let mut offsets = Vec::with_capacity(patches.len());
    for (rect, bytes) in patches {
        let row = (rect.width() * px_size) as usize;
        let padded = RenderDevice::align_copy_bytes_per_row(row);
        offsets.push((staging.len() as u64, padded as u32));
        for y in 0..rect.height() as usize {
            staging.extend_from_slice(&bytes[y * row..(y + 1) * row]);
            staging.resize(staging.len() + padded - row, 0);
        }
    }
    let buffer = render_device.create_buffer_with_data(
        &bevy::render::render_resource::BufferInitDescriptor {
            label: Some("processing_canvas_patches"),
            contents: &staging,
            usage: bevy::render::render_resource::BufferUsages::COPY_SRC,
        },
    );
    for ((rect, _), (offset, bytes_per_row)) in patches.iter().zip(offsets) {
        encoder.copy_buffer_to_texture(
            TexelCopyBufferInfo {
                buffer: &buffer,
                layout: TexelCopyBufferLayout {
                    offset,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: None,
                },
            },
            TexelCopyTextureInfo {
                texture,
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
}

#[derive(Component)]
pub struct Graphics {
    readback_buffer: bevy::render::render_resource::Buffer,
    pub texture_format: TextureFormat,
    pub size: Extent3d,
    /// CPU copy of the canvas, tightly packed; dropped whenever something draws
    pixels: Option<Vec<u8>>,
    /// Part of `pixels` written by `set` and not uploaded yet
    dirty: Option<URect>,
    /// Pixels written by `set` without a CPU copy and not uploaded yet, tightly packed, in order
    patches: Vec<(URect, Vec<u8>)>,
}

/// The surface that draws of this graphics as an image refer to.
#[derive(Component, Clone, Copy)]
#[relationship(relationship_target = SurfaceOwner)]
pub struct GraphicsSurface(pub Entity);

/// The graphics rendering into this surface.
#[derive(Component)]
#[relationship_target(relationship = GraphicsSurface)]
pub struct SurfaceOwner(Entity);

impl SurfaceOwner {
    pub fn graphics(&self) -> Entity {
        self.0
    }
}

/// The graphics a segment camera renders for, and the segment's index.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct GraphicsView {
    pub graphics: Entity,
    pub index: usize,
}

/// Segments share one main texture, and the first renders whenever the graphics does.
pub fn find_view_target<'a>(
    views: impl Iterator<Item = (&'a GraphicsView, &'a ViewTarget)>,
    entity: Entity,
) -> Option<&'a ViewTarget> {
    views
        .filter(|(view, _)| view.graphics == entity)
        .min_by_key(|(view, _)| view.index)
        .map(|(_, target)| target)
}

pub fn view_target(app: &mut App, entity: Entity) -> Result<&ViewTarget> {
    let rw = app.sub_app_mut(RenderApp).world_mut();
    let mut query = rw.query::<(&GraphicsView, &ViewTarget)>();
    find_view_target(query.iter(rw), entity).ok_or(ProcessingError::GraphicsNotFound)
}

/// A camera rendering one closed pass of a graphics' commands.
#[derive(Component)]
#[relationship(relationship_target = Segments)]
pub struct SegmentOf(pub Entity);

/// A graphics' segment cameras, reused from update to update.
#[derive(Component, Default)]
#[relationship_target(relationship = SegmentOf, linked_spawn)]
pub struct Segments(Vec<Entity>);

/// A camera that runs one filter over its graphics' canvas, ordered among the graphics' segments.
#[derive(Component)]
#[relationship(relationship_target = FilterSegments)]
pub struct FilterSegmentOf(pub Entity);

#[derive(Component, Default)]
#[relationship_target(relationship = FilterSegmentOf, linked_spawn)]
pub struct FilterSegments(Vec<Entity>);

/// The draw and filter passes a graphics has queued for the next update.
#[derive(Component, Default, Clone, Copy)]
pub(crate) struct PassCounts {
    segments: usize,
    filters: usize,
}

impl PassCounts {
    fn total(self) -> usize {
        self.segments + self.filters
    }
}

/// The graphics a pass closes and the segment it draws into.
#[derive(Clone, Copy)]
pub struct PassInput {
    pub graphics: Entity,
    pub segment: Entity,
}

macro_rules! graphics_mut {
    ($app:expr, $entity:expr) => {
        $app.world_mut()
            .get_entity_mut($entity)
            .map_err(|_| ProcessingError::GraphicsNotFound)?
    };
}

#[derive(Component)]
pub struct SurfaceSize(pub u32, pub u32);

/// Screen-space y flip applied after projection, so the world is y-down (origin top-left in 2D,
/// canvas center in 3D) like Processing's and p5.js WEBGL's, with transforms, cameras and lights
/// left untouched. The reflection mirrors triangle winding; every pipeline compensates with
/// `material::apply_processing_winding`.
pub(crate) const Y_FLIP: Mat4 = Mat4::from_cols(
    Vec4::new(1.0, 0.0, 0.0, 0.0),
    Vec4::new(0.0, -1.0, 0.0, 0.0),
    Vec4::new(0.0, 0.0, 1.0, 0.0),
    Vec4::new(0.0, 0.0, 0.0, 1.0),
);

/// Orthographic projection over a y-down world: `bottom` is the smallest visible y (screen
/// top), `top` the largest (screen bottom). `ortho()` converts from Processing's bounds.
#[derive(Debug, Clone, Reflect)]
pub struct ProcessingProjection {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
    /// a 2D canvas follows the render target size; an explicit `ortho()` keeps its bounds
    pub fit_canvas: bool,
}

impl ProcessingProjection {
    /// The 2D canvas: pixel units from the top-left corner.
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            left: 0.0,
            right: width,
            bottom: 0.0,
            top: height,
            // like bevy's 2d camera: the canvas plane sits mid-range, draw layers grow toward
            // the camera
            near: -1000.0,
            far: 1000.0,
            fit_canvas: true,
        }
    }
}

impl CameraProjection for ProcessingProjection {
    fn get_clip_from_view(&self) -> Mat4 {
        // far/near swapped for reverse-z, which the depth compare (GreaterEqual) assumes
        Y_FLIP
            * bevy::math::proj::orthographic(
                self.left,
                self.right,
                self.bottom,
                self.top,
                self.far,
                self.near,
            )
    }

    fn get_clip_from_view_for_sub(&self, _sub_view: &bevy::camera::SubCameraView) -> Mat4 {
        // sub-views are not supported on the canvas
        self.get_clip_from_view()
    }

    /// Bevy passes the logical viewport size, which is the canvas's pixel unit.
    fn update(&mut self, width: f32, height: f32) {
        if self.fit_canvas {
            self.left = 0.0;
            self.right = width;
            self.bottom = 0.0;
            self.top = height;
        }
    }

    fn far(&self) -> f32 {
        self.far
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        // order: bottom-right, top-right, top-left, bottom-left for near, then far
        let (l, r, b, t) = (self.left, self.right, self.bottom, self.top);
        [
            Vec3A::new(r, b, z_near),
            Vec3A::new(r, t, z_near),
            Vec3A::new(l, t, z_near),
            Vec3A::new(l, b, z_near),
            Vec3A::new(r, b, z_far),
            Vec3A::new(r, t, z_far),
            Vec3A::new(l, t, z_far),
            Vec3A::new(l, b, z_far),
        ]
    }
}

/// Perspective projection over the same y-down world (3D mode): bevy's reverse-z infinite
/// perspective with the screen-space y flip.
#[derive(Debug, Clone, Reflect)]
pub struct ProcessingPerspective {
    pub inner: PerspectiveProjection,
    /// the default 3D camera follows the canvas aspect; an explicit `perspective()` keeps its own
    pub fit_canvas: bool,
}

impl CameraProjection for ProcessingPerspective {
    fn get_clip_from_view(&self) -> Mat4 {
        Y_FLIP * self.inner.get_clip_from_view()
    }

    fn get_clip_from_view_for_sub(&self, sub_view: &bevy::camera::SubCameraView) -> Mat4 {
        Y_FLIP * self.inner.get_clip_from_view_for_sub(sub_view)
    }

    fn update(&mut self, width: f32, height: f32) {
        if self.fit_canvas {
            self.inner.update(width, height);
        }
    }

    fn far(&self) -> f32 {
        self.inner.far()
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        // the frustum is symmetric about the view axis, so the flip leaves the corner set as is
        self.inner.get_frustum_corners(z_near, z_far)
    }
}

/// Perspective projection through a window on the near plane, which need not be centered.
#[derive(Debug, Clone, Reflect)]
pub struct ProcessingFrustum {
    pub left: f32,
    pub right: f32,
    /// the smallest visible y on the near plane (screen top), as in `ProcessingProjection`
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
}

impl CameraProjection for ProcessingFrustum {
    fn get_clip_from_view(&self) -> Mat4 {
        let width = self.right - self.left;
        let height = self.top - self.bottom;
        // bevy's infinite reverse-z perspective, with the window's offset from the view axis
        Y_FLIP
            * Mat4::from_cols(
                Vec4::new(2.0 * self.near / width, 0.0, 0.0, 0.0),
                Vec4::new(0.0, 2.0 * self.near / height, 0.0, 0.0),
                Vec4::new(
                    (self.right + self.left) / width,
                    (self.top + self.bottom) / height,
                    0.0,
                    -1.0,
                ),
                Vec4::new(0.0, 0.0, self.near, 0.0),
            )
    }

    fn get_clip_from_view_for_sub(&self, _sub_view: &bevy::camera::SubCameraView) -> Mat4 {
        // sub-views are not supported on the canvas
        self.get_clip_from_view()
    }

    fn update(&mut self, _width: f32, _height: f32) {}

    fn far(&self) -> f32 {
        self.far
    }

    fn get_frustum_corners(&self, z_near: f32, z_far: f32) -> [Vec3A; 8] {
        // order: bottom-right, top-right, top-left, bottom-left for near, then far
        let corners = |z: f32| {
            let scale = z.abs() / self.near;
            let (l, r) = (self.left * scale, self.right * scale);
            let (b, t) = (self.bottom * scale, self.top * scale);
            [
                Vec3A::new(r, b, z),
                Vec3A::new(r, t, z),
                Vec3A::new(l, t, z),
                Vec3A::new(l, b, z),
            ]
        };
        let (near, far) = (corners(z_near), corners(z_far));
        [
            near[0], near[1], near[2], near[3], far[0], far[1], far[2], far[3],
        ]
    }
}

pub fn create(
    In((width, height, surface_entity, texture_format)): In<(u32, u32, Entity, TextureFormat)>,
    mut commands: Commands,
    mut layer_manager: ResMut<RenderLayersManager>,
    p_images: Query<&Image, With<Surface>>,
    windows: Query<&Window, With<Surface>>,
    render_device: Res<RenderDevice>,
) -> Result<Entity> {
    // find the surface entity, if it is an image, we will render to that image
    // otherwise we will render to the window
    let (target, physical_width, physical_height) = match p_images.get(surface_entity) {
        Ok(p_image) => (
            RenderTarget::Image(ImageRenderTarget::from(p_image.handle.clone())),
            p_image.size.width,
            p_image.size.height,
        ),
        Err(QueryEntityError::QueryDoesNotMatch(..)) => {
            let window = windows
                .get(surface_entity)
                .map_err(|_| ProcessingError::SurfaceNotFound)?;
            (
                RenderTarget::Window(WindowRef::Entity(surface_entity)),
                window.resolution.physical_width(),
                window.resolution.physical_height(),
            )
        }
        Err(_) => return Err(ProcessingError::SurfaceNotFound),
    };
    // allocate a new render layer for this graphics entity, which ensures that anything
    // drawn to this camera will only be visible to this camera
    let render_layer = layer_manager.allocate();

    let size = Extent3d {
        width: physical_width,
        height: physical_height,
        depth_or_array_layers: 1,
    };
    let readback_buffer = create_readback_buffer(
        &render_device,
        physical_width,
        physical_height,
        texture_format,
        "Graphics Readback Buffer",
    )
    .expect("Failed to create readback buffer");

    let is_hdr = bevy::render::view::texture_format_is_hdr(texture_format);

    let mut entity_commands = commands.spawn((
        Camera3d::default(),
        Camera {
            // the previous frame is kept unless a pass opens with `background()`; see
            // `flush_draw_commands`
            clear_color: ClearColorConfig::None,
            msaa_writeback: MsaaWriteback::Auto,
            ..default()
        },
        target,
        Tonemapping::None,
        // dithering only applies after tonemapping
        DebandDither::Disabled,
        // we need to be able to write to the texture
        CameraMainTextureUsages::default().with(TextureUsages::COPY_DST),
        Projection::custom(ProcessingProjection::new(width as f32, height as f32)),
        Transform::from_xyz(0.0, 0.0, BATCH_INDEX_STEP),
        render_layer,
        CommandBuffer::new(),
        RenderState::default(),
        (
            crate::color::ColorMode::default(),
            GraphicsSurface(surface_entity),
        ),
        SurfaceSize(width, height),
        Graphics {
            readback_buffer,
            texture_format,
            size,
            pixels: None,
            dirty: None,
            patches: Vec::new(),
        },
    ));
    // no ambient light until a sketch asks for one
    entity_commands.insert(crate::light::ambient(LinearRgba::BLACK, 0.0));
    entity_commands.insert(bevy::light::cluster::ClusterConfig::default());

    if is_hdr {
        entity_commands.insert(Hdr);
    }

    let entity = entity_commands.id();
    let main_texture = commands
        .spawn((
            MainTexture {
                format: Some(texture_format),
                ..default()
            },
            ChildOf(entity),
        ))
        .id();
    commands
        .entity(entity)
        .insert(CameraMainTexture(main_texture));

    Ok(entity)
}

#[allow(dead_code)]
pub fn resize(
    In((entity, width, height)): In<(Entity, u32, u32)>,
    mut graphics_query: Query<&mut Projection>,
) -> Result<()> {
    let mut projection = graphics_query
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    if let Projection::Custom(ref mut custom_proj) = *projection {
        custom_proj.update(width as f32, height as f32);
        Ok(())
    } else {
        panic!(
            "Expected custom projection for Processing graphics entity, this should not happen. If you are seeing this message, please report a bug."
        );
    }
}

pub fn sync_to_surface(
    mut graphics_query: Query<(&mut Graphics, &RenderTarget)>,
    windows: Query<&Window, (With<Surface>, Changed<Window>)>,
    render_device: Res<RenderDevice>,
) {
    for (mut graphics, target) in graphics_query.iter_mut() {
        let RenderTarget::Window(WindowRef::Entity(surface_entity)) = *target else {
            continue;
        };
        let Ok(window) = windows.get(surface_entity) else {
            continue;
        };
        let physical_w = window.resolution.physical_width();
        let physical_h = window.resolution.physical_height();
        if graphics.size.width == physical_w && graphics.size.height == physical_h {
            continue;
        }
        graphics.size = Extent3d {
            width: physical_w,
            height: physical_h,
            depth_or_array_layers: 1,
        };
        graphics.pixels = None;
        graphics.dirty = None;
        graphics.patches.clear();
        graphics.readback_buffer = create_readback_buffer(
            &render_device,
            physical_w,
            physical_h,
            graphics.texture_format,
            "Graphics Readback Buffer",
        )
        .expect("Failed to reallocate readback buffer");
    }
}

/// Light clusters span the view's depth range; Bevy's default lags frames behind a new light.
fn cluster_view_range(
    mut cameras: Query<
        (&Projection, &mut bevy::light::cluster::ClusterConfig),
        (Changed<Projection>, Or<(With<Graphics>, With<SegmentOf>)>),
    >,
) {
    use bevy::light::cluster::{ClusterConfig, ClusterFarZMode};
    for (projection, mut config) in &mut cameras {
        let far = ClusterFarZMode::Constant(projection.far());
        if let ClusterConfig::XYZ { z_config, .. } | ClusterConfig::FixedZ { z_config, .. } =
            &mut *config
        {
            z_config.far_z_mode = far;
        }
    }
}

/// The view `mode_3d()` sets up for a canvas, which `camera()`, `perspective()` and `ortho()`
/// fall back to for arguments left out.
#[derive(Debug, Clone, Copy)]
pub struct ViewDefaults {
    pub width: f32,
    pub height: f32,
    pub fov: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    /// Distance at which the canvas fills the view.
    pub camera_z: f32,
}

impl ViewDefaults {
    pub fn new(width: f32, height: f32) -> Self {
        let fov = std::f32::consts::PI / 3.0; // 60 degrees
        let camera_z = (height / 2.0) / (fov / 2.0).tan();
        Self {
            width,
            height,
            fov,
            aspect: width / height,
            // Processing4 uses near = camera_z / 10, but that clips anything closer
            // than ~camera_z/10 to the camera. Since `transform_set_position` lets the
            // user move the camera without recomputing the projection, a small fixed
            // near is safer and matches most engines' defaults.
            near: 1.0,
            far: camera_z * 10.0,
            camera_z,
        }
    }
}

pub fn view_defaults(In(entity): In<Entity>, sizes: Query<&SurfaceSize>) -> Result<ViewDefaults> {
    let SurfaceSize(width, height) = sizes
        .get(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    Ok(ViewDefaults::new(*width as f32, *height as f32))
}

pub fn mode_3d(
    In(entity): In<Entity>,
    mut projections: Query<&mut Projection>,
    mut transforms: Query<&mut Transform>,
    mut states: Query<&mut RenderState>,
    sizes: Query<&SurfaceSize>,
) -> Result<()> {
    if let Ok(mut state) = states.get_mut(entity) {
        state.three_d = true;
    }
    let SurfaceSize(width, height) = sizes
        .get(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    let ViewDefaults {
        fov,
        aspect,
        near,
        far,
        camera_z,
        ..
    } = ViewDefaults::new(*width as f32, *height as f32);
    let near_clip_plane = vec4(0.0, 0.0, -1.0, -near);

    let mut projection = projections
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *projection = Projection::custom(ProcessingPerspective {
        inner: PerspectiveProjection {
            fov,
            aspect_ratio: aspect,
            near,
            far,
            near_clip_plane,
        },
        fit_canvas: true,
    });

    let mut transform = transforms
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    // origin at the canvas center, +z toward the viewer; the projection's y flip makes +y
    // point down the screen
    *transform = Transform::from_xyz(0.0, 0.0, camera_z).looking_at(Vec3::ZERO, Vec3::Y);

    Ok(())
}

pub fn mode_2d(
    In(entity): In<Entity>,
    mut projections: Query<&mut Projection>,
    mut transforms: Query<&mut Transform>,
    mut states: Query<&mut RenderState>,
    sizes: Query<&SurfaceSize>,
) -> Result<()> {
    if let Ok(mut state) = states.get_mut(entity) {
        state.three_d = false;
    }
    let SurfaceSize(width, height) = sizes
        .get(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    let mut projection = projections
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *projection = Projection::custom(ProcessingProjection::new(*width as f32, *height as f32));

    let mut transform = transforms
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *transform = Transform::from_xyz(0.0, 0.0, BATCH_INDEX_STEP);

    Ok(())
}

pub fn perspective(
    In((entity, inner, fit_canvas)): In<(Entity, PerspectiveProjection, bool)>,
    mut projections: Query<&mut Projection>,
) -> Result<()> {
    let mut projection = projections
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *projection = Projection::custom(ProcessingPerspective { inner, fit_canvas });

    Ok(())
}

/// The edges of the visible volume, for `ortho()` and `frustum()`. As in Processing, `bottom`
/// and `top` are heights above the view axis: the top of the screen shows y = `-top`.
pub struct ViewBounds {
    pub left: f32,
    pub right: f32,
    pub bottom: f32,
    pub top: f32,
    pub near: f32,
    pub far: f32,
}

pub fn ortho(
    In((
        entity,
        ViewBounds {
            left,
            right,
            bottom,
            top,
            near,
            far,
        },
    )): In<(Entity, ViewBounds)>,
    mut projections: Query<&mut Projection>,
) -> Result<()> {
    let mut projection = projections
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *projection = Projection::custom(ProcessingProjection {
        left,
        right,
        bottom: -top,
        top: -bottom,
        near,
        far,
        fit_canvas: false,
    });

    Ok(())
}

pub fn frustum(
    In((entity, bounds)): In<(Entity, ViewBounds)>,
    mut projections: Query<&mut Projection>,
) -> Result<()> {
    let ViewBounds {
        left,
        right,
        bottom,
        top,
        near,
        far,
    } = bounds;
    if left == right || bottom == top || near <= 0.0 || far <= near {
        return Err(ProcessingError::InvalidArgument(
            "frustum() needs left != right, bottom != top and 0 < near < far".to_string(),
        ));
    }
    let mut projection = projections
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    *projection = Projection::custom(ProcessingFrustum {
        left,
        right,
        bottom: -top,
        top: -bottom,
        near,
        far,
    });

    Ok(())
}

pub fn world_from_screen(
    In((entity, sx, sy, depth)): In<(Entity, f32, f32, f32)>,
    cameras: Query<(&bevy::camera::Camera, &GlobalTransform)>,
) -> Result<Vec3> {
    let (camera, transform) = cameras
        .get(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    let ndc_xy = camera
        .viewport_to_ndc(Vec2::new(sx, sy))
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    let ndc_z = (1.0 - depth).max(f32::EPSILON);
    let world: Vec3 = camera
        .ndc_to_world(transform, ndc_xy.extend(ndc_z))
        .ok_or(ProcessingError::GraphicsNotFound)?;
    Ok(world)
}

pub const DEFAULT_BLOOM_INTENSITY: f32 = bevy::post_process::bloom::Bloom::NATURAL.intensity;

pub fn bloom(
    In((entity, intensity, threshold)): In<(Entity, f32, f32)>,
    mut commands: Commands,
) -> Result<()> {
    use bevy::post_process::bloom::{Bloom, BloomCompositeMode, BloomPrefilter};

    let mut bloom = Bloom::NATURAL;
    bloom.intensity = intensity;
    if threshold > 0.0 {
        bloom.composite_mode = BloomCompositeMode::Additive;
        bloom.prefilter = BloomPrefilter {
            threshold,
            threshold_softness: 0.5,
        };
    }

    commands.entity(entity).insert((bloom, Hdr));
    Ok(())
}

pub fn no_bloom(In(entity): In<Entity>, mut commands: Commands) -> Result<()> {
    use bevy::post_process::bloom::Bloom;

    commands.entity(entity).remove::<Bloom>();
    Ok(())
}

pub fn parse_tonemapping(s: &str) -> Option<Tonemapping> {
    use processing_core::constants as consts;
    [
        (consts::PBR_NEUTRAL, Tonemapping::KhronosPbrNeutral),
        (consts::AGX, Tonemapping::AgX),
        (consts::ACES, Tonemapping::AcesFitted),
        (consts::TONY_MC_MAPFACE, Tonemapping::TonyMcMapface),
        (consts::BLENDER_FILMIC, Tonemapping::BlenderFilmic),
        (consts::REINHARD, Tonemapping::Reinhard),
        (consts::REINHARD_LUMINANCE, Tonemapping::ReinhardLuminance),
        (
            consts::SOMEWHAT_BORING_DISPLAY_TRANSFORM,
            Tonemapping::SomewhatBoringDisplayTransform,
        ),
    ]
    .into_iter()
    .find_map(|(name, tm)| s.eq_ignore_ascii_case(name).then_some(tm))
}

pub fn tonemapping_from_u8(v: u8) -> Option<Tonemapping> {
    match v {
        0 => Some(Tonemapping::KhronosPbrNeutral),
        1 => Some(Tonemapping::AgX),
        2 => Some(Tonemapping::AcesFitted),
        3 => Some(Tonemapping::TonyMcMapface),
        4 => Some(Tonemapping::BlenderFilmic),
        5 => Some(Tonemapping::Reinhard),
        6 => Some(Tonemapping::ReinhardLuminance),
        7 => Some(Tonemapping::SomewhatBoringDisplayTransform),
        _ => None,
    }
}

pub fn set_tonemapping(
    In((entity, tonemapping)): In<(Entity, Tonemapping)>,
    mut query: Query<(&mut Tonemapping, &mut DebandDither)>,
) -> Result<()> {
    let (mut current, mut dither) = query
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    *dither = if tonemapping == Tonemapping::None {
        DebandDither::Disabled
    } else {
        DebandDither::Enabled
    };
    *current = tonemapping;
    Ok(())
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    mut layer_manager: ResMut<RenderLayersManager>,
    graphics_query: Query<(&RenderLayers, Option<&Segments>)>,
    segment_layers: Query<&RenderLayers, With<SegmentOf>>,
) -> Result<()> {
    let Ok((render_layers, segments)) = graphics_query.get(entity) else {
        return Err(ProcessingError::GraphicsNotFound);
    };

    layer_manager.free(render_layers.clone());
    for layers in segment_layers
        .iter_many(segments.into_iter().flat_map(|s| s.0.iter()))
        .flatten()
    {
        layer_manager.free(layers.clone());
    }
    commands.entity(entity).despawn();
    Ok(())
}

pub fn begin_draw(app: &mut App, entity: Entity) -> Result<()> {
    if is_queued(app, entity) {
        crate::render::retire_draw_transients(app.world_mut(), entity);
    }
    app.world_mut()
        .run_system_cached_with(begin_frame, entity)
        .unwrap()
}

pub(crate) fn begin_frame(
    In(entity): In<Entity>,
    mut commands: Commands,
    mut state_query: Query<&mut RenderState>,
) -> Result<()> {
    let mut state = state_query
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    state.begin_frame();
    commands.entity(entity).despawn_related::<DrawTransients>();
    Ok(())
}

/// The model matrix after the commands recorded so far, without closing them.
pub fn current_matrix(world: &mut World, entity: Entity) -> Result<bevy::math::Affine3A> {
    let (start, mut transform) = match world
        .get_mut::<CommandBuffer>(entity)
        .and_then(|mut buffer| buffer.recorded_transform.take())
    {
        Some(recorded) => (recorded.command_count, recorded.state),
        None => (
            0,
            world
                .get::<RenderState>(entity)
                .ok_or(ProcessingError::GraphicsNotFound)?
                .transform
                .clone(),
        ),
    };
    let Some(mut buffer) = world.get_mut::<CommandBuffer>(entity) else {
        return Ok(transform.current());
    };
    for cmd in buffer.commands.iter().skip(start) {
        transform.apply_command(cmd);
    }
    let end = buffer.commands.len();
    let current = transform.current();
    if end > 0 {
        buffer.recorded_transform = Some(crate::render::command::Recorded {
            command_count: end,
            state: transform,
        });
    }
    Ok(current)
}

pub fn get_matrix(world: &mut World, entity: Entity) -> Result<Mat4> {
    Ok(Mat4::from(current_matrix(world, entity)?))
}

pub fn model_point(world: &mut World, entity: Entity, point: Vec3) -> Result<Vec3> {
    Ok(current_matrix(world, entity)?.transform_point3(point))
}

pub fn screen_point(world: &mut World, entity: Entity, point: Vec3) -> Result<Vec3> {
    let world_point = model_point(world, entity, point)?;
    let (projection, camera_transform, size) = world
        .get_entity(entity)
        .ok()
        .and_then(|e| {
            Some((
                e.get::<Projection>()?,
                e.get::<Transform>()?,
                e.get::<SurfaceSize>()?,
            ))
        })
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let world = world_point;
    let clip_from_view = projection.get_clip_from_view();
    let view_from_world = camera_transform.to_matrix().inverse();
    let clip = clip_from_view * view_from_world * world.extend(1.0);
    if clip.w == 0.0 {
        return Ok(Vec3::ZERO);
    }
    let ndc = clip.truncate() / clip.w;
    let SurfaceSize(width, height) = *size;
    Ok(Vec3::new(
        (ndc.x + 1.0) * 0.5 * width as f32,
        (1.0 - ndc.y) * 0.5 * height as f32,
        ndc.z,
    ))
}

/// A camera that renders in the next update.
#[derive(Component)]
pub(crate) struct Queued;

/// The order queued graphics render in, counting up with every close.
#[derive(Resource, Default)]
pub(crate) struct QueueOrder(isize);

impl QueueOrder {
    pub fn current(&self) -> isize {
        self.0
    }

    pub fn advance(&mut self) -> isize {
        self.0 += 1;
        self.0
    }
}

/// Renders the queued graphics.
pub fn pump(app: &mut App) {
    app.update();
}

/// Renders the queued graphics, if there are any.
pub fn settle(app: &mut App) {
    if app.world_mut().run_system_cached(anything_queued).unwrap() {
        pump(app);
    }
}

fn anything_queued(queued: Query<(), With<Queued>>) -> bool {
    !queued.is_empty()
}

fn is_queued(app: &App, entity: Entity) -> bool {
    app.world().entity(entity).contains::<PassCounts>()
}

/// Gives `camera` the next place in the frame order and queues it, returning its order.
pub(crate) fn enqueue_camera(world: &mut World, camera: Entity) -> isize {
    crate::compute_camera::seal(world);
    let order = world.resource_mut::<QueueOrder>().advance();
    if let Some(mut camera) = world.get_mut::<Camera>(camera) {
        camera.order = order;
    }
    world.entity_mut(camera).insert(Queued);
    order
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    ClosingUsers,
    Processing,
}

/// Graphics currently closing or publishing.
#[derive(Resource, Default)]
struct Closing(EntityHashMap<Phase>);

fn phase(app: &App, graphics: Entity) -> Option<Phase> {
    app.world()
        .get_resource::<Closing>()
        .and_then(|closing| closing.0.get(&graphics).copied())
}

fn set_phase(app: &mut App, graphics: Entity, phase: Option<Phase>) {
    let mut closing = app
        .world_mut()
        .get_resource_or_insert_with(Closing::default);
    match phase {
        Some(phase) => closing.0.insert(graphics, phase),
        None => closing.0.remove(&graphics),
    };
}

/// Whether `graphics` is being closed or published.
pub(crate) fn is_closing(world: &World, graphics: Entity) -> bool {
    world
        .get_resource::<Closing>()
        .is_some_and(|closing| closing.0.contains_key(&graphics))
}

/// Turns the commands drawn so far into this graphics' pass, rendered by the next update.
pub fn close(app: &mut App, entity: Entity) -> Result<()> {
    app.world()
        .get_entity(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    if phase(app, entity).is_some() {
        return Ok(());
    }
    set_phase(app, entity, Some(Phase::ClosingUsers));
    let result = close_passes(app, entity);
    set_phase(app, entity, None);
    result
}

fn close_passes(app: &mut App, entity: Entity) -> Result<()> {
    crate::access::close_graphics_users(app, entity)?;
    set_phase(app, entity, Some(Phase::Processing));
    upload_dirty(app, entity)?;
    let presents = app.world().entity(entity).contains::<Present>();
    if !has_commands(app, entity) && !presents && !has_patches(app.world(), entity) {
        return Ok(());
    }
    if has_commands(app, entity)
        && let Some(mut graphics) = app.world_mut().get_mut::<Graphics>(entity)
    {
        keep_dirty(&mut graphics)?;
        graphics.pixels = None;
    }
    loop {
        close_segment(app, entity)?;
        if !has_commands(app, entity) {
            return Ok(());
        }
    }
}

/// Passes a graphics can queue before an update renders them.
const MAX_QUEUED_SEGMENTS: usize = 64;

fn pass_counts(world: &World, entity: Entity) -> Result<PassCounts> {
    Ok(world
        .get_entity(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?
        .get::<PassCounts>()
        .copied()
        .unwrap_or_default())
}

/// Renders what `graphics` has queued if it can't queue another pass.
fn make_room(app: &mut App, graphics: Entity) -> Result<()> {
    if pass_counts(app.world(), graphics)?.total() >= MAX_QUEUED_SEGMENTS {
        pump(app);
    }
    Ok(())
}

fn close_segment(app: &mut App, entity: Entity) -> Result<()> {
    let reads = recorded_reads(app.world(), entity);
    publish_read(app, Some(entity), &reads)?;
    make_room(app, entity)?;
    let world = app.world_mut();
    let presents = world
        .get_entity(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?
        .contains::<Present>();
    if presents {
        world.entity_mut(entity).remove::<NeedsPublish>();
    }
    let mut carried = Vec::new();
    crate::access::carried(world, entity, |read| carried.push(read));
    let segment = prepare_segment(world, entity)?;
    flush_segment(world, entity, segment);
    crate::access::queue_pass(world, entity, carried, presents);
    crate::access::dependencies_changed(world);
    Ok(())
}

/// What the recorded commands of `entity` and its carried style read.
fn recorded_reads(world: &World, entity: Entity) -> crate::access::AccessSet {
    let mut reads = crate::access::AccessSet::default();
    if let Some(buffer) = world.get::<crate::render::command::CommandBuffer>(entity) {
        for &referenced in buffer.references.keys() {
            reads.uses(world, referenced);
        }
    }
    crate::access::carried(world, entity, |read| reads.uses(world, read));
    reads
}

/// Takes the next segment camera of `entity`, synced and queued in frame order.
fn prepare_segment(world: &mut World, entity: Entity) -> Result<Entity> {
    let mut counts = pass_counts(world, entity)?;
    let segment = segment(world, entity, counts.segments);
    sync_segment(world, entity, segment);
    let patches = take_patches(world, entity)?;
    world.entity_mut(segment).insert(patches);
    crate::render::share_draw_transients(world, entity, segment);
    enqueue_camera(world, segment);
    counts.segments += 1;
    world.entity_mut(entity).insert(counts);
    Ok(segment)
}

fn flush_segment(world: &mut World, entity: Entity, segment: Entity) {
    world
        .run_system_cached_with(crate::render::clear_flush_transients, segment)
        .unwrap();
    world
        .run_system_cached_with(
            crate::render::flush_draw_commands,
            PassInput {
                graphics: entity,
                segment,
            },
        )
        .unwrap();
}

/// The graphics' output is behind its texture.
#[derive(Component)]
pub(crate) struct NeedsPublish;

/// Queues an empty pass of `graphics` that brings its output up to its texture.
fn publish(app: &mut App, graphics: Entity) -> Result<()> {
    if app.world().get::<NeedsPublish>(graphics).is_none() || has_commands(app, graphics) {
        return Ok(());
    }
    let outer = phase(app, graphics);
    if outer == Some(Phase::Processing) {
        return Ok(());
    }
    set_phase(app, graphics, Some(Phase::Processing));
    let result = publish_pass(app, graphics);
    set_phase(app, graphics, outer);
    if let Ok(mut entity) = app.world_mut().get_entity_mut(graphics) {
        entity.remove::<Present>();
        if result.is_err() {
            entity.insert(NeedsPublish);
        }
    }
    result
}

fn publish_pass(app: &mut App, graphics: Entity) -> Result<()> {
    upload_dirty(app, graphics)?;
    let mut entity = app
        .world_mut()
        .get_entity_mut(graphics)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;
    entity.remove::<NeedsPublish>();
    entity.insert(Present);
    close_segment(app, graphics)
}

/// Publishes the graphics other than `reader` whose output `reads` includes.
pub(crate) fn publish_read(
    app: &mut App,
    reader: Option<Entity>,
    reads: &crate::access::AccessSet,
) -> Result<()> {
    let world = app.world();
    let mut behind: Vec<Entity> = reads
        .entities()
        .filter_map(|read| {
            if world.get::<GraphicsSurface>(read).is_some() {
                Some(read)
            } else {
                world.get::<SurfaceOwner>(read).map(SurfaceOwner::graphics)
            }
        })
        .filter(|&graphics| {
            Some(graphics) != reader && world.get::<NeedsPublish>(graphics).is_some()
        })
        .collect();
    behind.sort();
    behind.dedup();
    for graphics in behind {
        publish(app, graphics)?;
    }
    Ok(())
}

/// Queues `filter`, which reads and writes `access`, to run over `graphics` after its passes so far.
pub(crate) fn queue_filter(
    app: &mut App,
    graphics: Entity,
    filter: crate::render::filter::QueuedFilter,
    access: &crate::access::AccessSet,
) -> Result<()> {
    make_room(app, graphics)?;
    let world = app.world_mut();
    world
        .resource_mut::<crate::access::QueuedAccess>()
        .record(access);
    let mut counts = pass_counts(world, graphics)?;
    let camera = match world
        .get::<FilterSegments>(graphics)
        .and_then(|cameras| cameras.0.get(counts.filters))
    {
        Some(&camera) => camera,
        None => {
            let main_texture = world.get::<CameraMainTexture>(graphics).map(|t| t.0);
            let mut camera = world.spawn((
                FilterSegmentOf(graphics),
                Camera {
                    clear_color: ClearColorConfig::None,
                    output_mode: CameraOutputMode::Skip,
                    ..default()
                },
                bevy::render::camera::CameraRenderGraph::new(crate::render::filter::FilterGraph),
                RenderLayers::none(),
                Msaa::Off,
            ));
            if let Some(main_texture) = main_texture {
                camera.insert(CameraMainTexture(main_texture));
            }
            camera.id()
        }
    };
    sync_target(world, graphics, camera);
    enqueue_camera(world, camera);
    world.entity_mut(camera).insert(filter);
    counts.filters += 1;
    world.entity_mut(graphics).insert((counts, NeedsPublish));
    Ok(())
}

fn copy<C: Component + Clone>(world: &mut World, from: Entity, to: Entity) {
    match world.get::<C>(from).cloned() {
        Some(component) => {
            world.entity_mut(to).insert(component);
        }
        None => {
            world.entity_mut(to).remove::<C>();
        }
    }
}

/// Gives a camera rendering into `graphics` its target and texture settings.
fn sync_target(world: &mut World, graphics: Entity, camera: Entity) {
    copy::<RenderTarget>(world, graphics, camera);
    copy::<Hdr>(world, graphics, camera);
    copy::<CameraMainTextureUsages>(world, graphics, camera);
}

/// The graphics' `index`th segment camera, made on first use.
fn segment(world: &mut World, graphics: Entity, index: usize) -> Entity {
    if let Some(&segment) = world
        .get::<Segments>(graphics)
        .and_then(|segments| segments.0.get(index))
    {
        return segment;
    }
    let layers = world.resource_mut::<RenderLayersManager>().allocate();
    let main_texture = world.get::<CameraMainTexture>(graphics).map(|t| t.0);
    let mut segment = world.spawn((
        SegmentOf(graphics),
        GraphicsView { graphics, index },
        layers,
        crate::render::pool::DrawPool::default(),
        crate::render::pool::BatchPool::default(),
        crate::image::BackgroundBlit::default(),
        GraphicsPatches::default(),
    ));
    if let Some(main_texture) = main_texture {
        segment.insert(CameraMainTexture(main_texture));
    }
    segment.id()
}

/// Gives a segment the view and camera settings the graphics has now.
fn sync_segment(world: &mut World, graphics: Entity, segment: Entity) {
    sync_target(world, graphics, segment);
    copy::<Camera3d>(world, graphics, segment);
    copy::<Camera>(world, graphics, segment);
    copy::<Projection>(world, graphics, segment);
    copy::<Transform>(world, graphics, segment);
    copy::<Tonemapping>(world, graphics, segment);
    copy::<DebandDither>(world, graphics, segment);
    copy::<Msaa>(world, graphics, segment);
    copy::<ClusterConfig>(world, graphics, segment);
    copy::<Bloom>(world, graphics, segment);
}

/// Brings the target up to date with what was drawn so far.
pub fn flush(app: &mut App, entity: Entity) -> Result<()> {
    close(app, entity)?;
    if is_queued(app, entity) {
        pump(app);
    }
    Ok(())
}

/// Closes the commands drawn so far, if there are any; no update.
pub fn flush_pending(app: &mut App, entity: Entity) -> Result<()> {
    if has_commands(app, entity) {
        close(app, entity)
    } else {
        upload_dirty(app, entity)?;
        publish(app, entity)
    }
}

/// How many times a graphics has been drawn or written to; it changes when its picture may have.
pub fn changes(app: &App, entity: Entity) -> Result<u64> {
    app.world()
        .get::<CommandBuffer>(entity)
        .map(|buffer| buffer.changes)
        .ok_or(ProcessingError::GraphicsNotFound)
}

fn has_commands(app: &App, entity: Entity) -> bool {
    app.world()
        .get::<CommandBuffer>(entity)
        .is_some_and(|buffer| !buffer.commands.is_empty())
}

/// Uploads the canvas pixels `set` wrote since the last upload
fn upload_dirty(app: &mut App, entity: Entity) -> Result<()> {
    let Some(graphics) = app.world().get::<Graphics>(entity) else {
        return Ok(());
    };
    if graphics.dirty.is_none() && graphics.patches.is_empty() {
        return Ok(());
    }
    let (size, format) = (graphics.size, graphics.texture_format);
    if crate::access::write(app, entity, false)? != crate::access::Plan::Now {
        return Ok(());
    }
    let texture = view_target(app, entity)?.main_texture().clone();
    let (dirty, patches) = {
        let mut graphics = app
            .world_mut()
            .get_mut::<Graphics>(entity)
            .ok_or(ProcessingError::GraphicsNotFound)?;
        (graphics.dirty.take(), std::mem::take(&mut graphics.patches))
    };
    let world = app.world();
    if let Some(rect) = dirty
        && let Some(data) = world
            .get::<Graphics>(entity)
            .and_then(|g| g.pixels.as_deref())
    {
        crate::image::write_rect(
            world.resource::<RenderQueue>(),
            &texture,
            data,
            size,
            format,
            rect,
        )?;
    }
    if !patches.is_empty() {
        let px_size = pixel_size(format)?;
        app.world_mut()
            .run_system_cached_with(upload_patches, (texture, patches, px_size as u32))
            .unwrap();
    }
    mark_unpublished(app.world_mut(), entity);
    Ok(())
}

/// Whether `graphics` has pixels written while its passes were queued.
fn has_patches(world: &World, graphics: Entity) -> bool {
    world
        .get::<Graphics>(graphics)
        .is_some_and(|g| !g.patches.is_empty() || g.dirty.is_some())
}

/// Takes the pixels written to `graphics` and not uploaded, for its next pass to apply.
fn take_patches(world: &mut World, graphics: Entity) -> Result<GraphicsPatches> {
    let mut g = world
        .get_mut::<Graphics>(graphics)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let px_size = pixel_size(g.texture_format)? as u32;
    keep_dirty(&mut g)?;
    let patches = std::mem::take(&mut g.patches);
    Ok(GraphicsPatches { patches, px_size })
}

/// Copies the pixels written to the CPU copy and not yet uploaded into a patch.
fn keep_dirty(graphics: &mut Graphics) -> Result<()> {
    let px_size = pixel_size(graphics.texture_format)?;
    if let Some(rect) = graphics.dirty.take()
        && let Some(data) = graphics.pixels.as_deref()
    {
        let stride = graphics.size.width as usize * px_size;
        let run = rect.width() as usize * px_size;
        let mut bytes = Vec::with_capacity(run * rect.height() as usize);
        for y in rect.min.y..rect.max.y {
            let start = y as usize * stride + rect.min.x as usize * px_size;
            bytes.extend_from_slice(&data[start..start + run]);
        }
        graphics.patches.push((rect, bytes));
    }
    Ok(())
}

/// The output of `graphics` no longer shows its canvas.
fn mark_unpublished(world: &mut World, graphics: Entity) {
    if world.get::<NeedsPublish>(graphics).is_none() {
        world.entity_mut(graphics).insert(NeedsPublish);
    }
}

fn upload_patches(
    In((texture, patches, px_size)): In<(Texture, Vec<(URect, Vec<u8>)>, u32)>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) {
    let mut encoder = render_device.create_command_encoder(&CommandEncoderDescriptor {
        label: Some("processing_canvas_patches"),
    });
    encode_patches(&render_device, &mut encoder, &texture, &patches, px_size);
    render_queue.submit(std::iter::once(encoder.finish()));
}

/// The canvas texture for a GPU reader, with pending `set` pixels uploaded
pub fn main_texture(app: &mut App, entity: Entity) -> Result<Texture> {
    upload_dirty(app, entity)?;
    Ok(view_target(app, entity)?.main_texture().clone())
}

/// Drops the CPU copy and marks the output stale after something other than a pass wrote the canvas
pub fn invalidate_pixels(app: &mut App, entity: Entity) {
    if let Some(mut graphics) = app.world_mut().get_mut::<Graphics>(entity) {
        graphics.pixels = None;
        graphics.dirty = None;
        if let Some(mut buffer) = app.world_mut().get_mut::<CommandBuffer>(entity) {
            buffer.changes += 1;
        }
        mark_unpublished(app.world_mut(), entity);
    }
}

/// Makes the CPU copy current: one readback serves every read until the next draw
fn ensure_pixels(app: &mut App, entity: Entity) -> Result<()> {
    let cached = app
        .world()
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?
        .pixels
        .is_some();
    if cached && !has_commands(app, entity) {
        return Ok(());
    }
    flush(app, entity)?;
    let texture = view_target(app, entity)?.main_texture().clone();
    app.world_mut()
        .run_system_cached_with(readback_raw, (entity, texture))
        .unwrap()
}

/// The canvas pixels in its texture format
pub fn read_pixels(app: &mut App, entity: Entity) -> Result<ReadbackData> {
    ensure_pixels(app, entity)?;
    let graphics = app
        .world()
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    Ok(ReadbackData {
        bytes: graphics.pixels.clone().unwrap_or_default(),
        format: graphics.texture_format,
        width: graphics.size.width,
        height: graphics.size.height,
    })
}

/// Physical pixels per logical pixel on each axis
fn pixel_scale(app: &App, entity: Entity) -> Result<(u32, u32, f64, f64)> {
    let world = app.world();
    let size = world
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?
        .size;
    let (lw, lh) = world
        .get::<SurfaceSize>(entity)
        .map_or((size.width, size.height), |s| (s.0.max(1), s.1.max(1)));
    Ok((
        lw,
        lh,
        size.width as f64 / lw as f64,
        size.height as f64 / lh as f64,
    ))
}

/// The color of logical pixel (`lx`, `ly`), an alpha-weighted average of its physical pixels.
fn logical_pixel(
    data: &[u8],
    format: TextureFormat,
    (pw, ph): (usize, usize),
    (sx, sy): (f64, f64),
    lx: i64,
    ly: i64,
) -> Result<LinearRgba> {
    let px_size = pixel_size(format)?;
    let px0 = ((lx as f64 * sx) as usize).min(pw - 1);
    let py0 = ((ly as f64 * sy) as usize).min(ph - 1);
    let px1 = (((lx + 1) as f64 * sx) as usize).clamp(px0 + 1, pw);
    let py1 = (((ly + 1) as f64 * sy) as usize).clamp(py0 + 1, ph);
    let mut sum = [0.0f32; 4];
    for py in py0..py1 {
        for px in px0..px1 {
            let at = (py * pw + px) * px_size;
            let p = crate::image::decode_pixel(&data[at..at + px_size], format)?;
            sum[0] += p.red * p.alpha;
            sum[1] += p.green * p.alpha;
            sum[2] += p.blue * p.alpha;
            sum[3] += p.alpha;
        }
    }
    if sum[3] <= 0.0 {
        return Ok(LinearRgba::NONE);
    }
    let count = ((px1 - px0) * (py1 - py0)) as f32;
    Ok(LinearRgba::new(
        sum[0] / sum[3],
        sum[1] / sum[3],
        sum[2] / sum[3],
        sum[3] / count,
    ))
}

/// The pixel at logical (`x`, `y`); `None` outside the canvas
pub fn get_pixel(app: &mut App, entity: Entity, x: i64, y: i64) -> Result<Option<LinearRgba>> {
    let (lw, lh, sx, sy) = pixel_scale(app, entity)?;
    if x < 0 || y < 0 || x >= lw as i64 || y >= lh as i64 {
        return Ok(None);
    }
    ensure_pixels(app, entity)?;
    let graphics = app
        .world()
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let Some(data) = graphics.pixels.as_deref() else {
        return Ok(None);
    };
    let physical = (graphics.size.width as usize, graphics.size.height as usize);
    logical_pixel(data, graphics.texture_format, physical, (sx, sy), x, y).map(Some)
}

/// A new `width` x `height` image of the logical block at (`x`, `y`).
pub fn get_region(
    app: &mut App,
    entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
) -> Result<Entity> {
    if width == 0 || height == 0 {
        return Err(ProcessingError::InvalidArgument(
            "a sub-image needs a width and height above zero".to_string(),
        ));
    }
    let (lw, lh, sx, sy) = pixel_scale(app, entity)?;
    ensure_pixels(app, entity)?;
    let graphics = app
        .world()
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let data = graphics
        .pixels
        .as_deref()
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let format = graphics.texture_format;
    let (pw, ph) = (graphics.size.width as usize, graphics.size.height as usize);

    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for row in 0..height as i64 {
        for col in 0..width as i64 {
            let (lx, ly) = (x + col, y + row);
            if lx < 0 || ly < 0 || lx >= lw as i64 || ly >= lh as i64 {
                pixels.push(LinearRgba::NONE);
                continue;
            }
            pixels.push(logical_pixel(data, format, (pw, ph), (sx, sy), lx, ly)?);
        }
    }

    let format = TextureFormat::Rgba8UnormSrgb;
    let bytes = pixels_to_bytes(&pixels, format)?;
    let size = Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    Ok(app
        .world_mut()
        .run_system_cached_with(crate::image::create, (size, bytes, format))
        .unwrap())
}

/// Sets the pixel at logical (`x`, `y`), which covers a block of physical pixels
pub fn set_pixel(app: &mut App, entity: Entity, x: i64, y: i64, color: LinearRgba) -> Result<()> {
    let (lw, lh, sx, sy) = pixel_scale(app, entity)?;
    if x < 0 || y < 0 || x >= lw as i64 || y >= lh as i64 {
        return Ok(());
    }
    let x0 = (x as f64 * sx) as i64;
    let y0 = (y as f64 * sy) as i64;
    let w = (((x + 1) as f64 * sx) as i64 - x0).max(1) as u32;
    let h = (((y + 1) as f64 * sy) as i64 - y0).max(1) as u32;
    write_region(app, entity, x0, y0, w, h, &vec![color; (w * h) as usize])
}

/// Writes a block of physical pixels at (`x`, `y`); parts outside the canvas are dropped
pub fn write_region(
    app: &mut App,
    entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    pixels: &[LinearRgba],
) -> Result<()> {
    if pixels.len() != (width * height) as usize {
        return Err(ProcessingError::InvalidArgument(format!(
            "Expected {} pixels for {width}x{height} region, got {}",
            width * height,
            pixels.len()
        )));
    }
    let size = app
        .world()
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?
        .size;
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + width as i64).min(size.width as i64);
    let y1 = (y + height as i64).min(size.height as i64);
    if x1 <= x0 || y1 <= y0 {
        return Ok(());
    }
    if let Some(mut buffer) = app.world_mut().get_mut::<CommandBuffer>(entity) {
        buffer.changes += 1;
    }
    if has_commands(app, entity) {
        close(app, entity)?;
    } else {
        crate::access::close_readers(app, entity)?;
    }
    let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let clipped: Vec<LinearRgba> = (y0..y1)
        .flat_map(|dy| {
            let row = (dy - y) as usize * width as usize + (x0 - x) as usize;
            pixels[row..row + cw as usize].iter().copied()
        })
        .collect();
    let rect = URect::new(x0 as u32, y0 as u32, x1 as u32, y1 as u32);

    let mut graphics = app
        .world_mut()
        .get_mut::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let format = graphics.texture_format;
    let px_size = pixel_size(format)?;
    let bytes = pixels_to_bytes(&clipped, format)?;
    let graphics = &mut *graphics;
    if let Some(data) = graphics.pixels.as_mut() {
        // the CPU copy is current, so patch it and upload the touched rect once at the next flush
        let stride = size.width as usize * px_size;
        let run = cw as usize * px_size;
        for row in 0..ch as usize {
            let dst = (y0 as usize + row) * stride + x0 as usize * px_size;
            data[dst..dst + run].copy_from_slice(&bytes[row * run..(row + 1) * run]);
        }
        graphics.dirty = Some(graphics.dirty.map_or(rect, |d| d.union(rect)));
        mark_unpublished(app.world_mut(), entity);
        return Ok(());
    }
    app.world_mut()
        .get_mut::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?
        .patches
        .push((rect, bytes));
    mark_unpublished(app.world_mut(), entity);
    Ok(())
}

pub fn apply_filter(app: &mut App, graphics: Entity, filter: Entity) -> Result<()> {
    filter::apply(app, graphics, filter)
}

/// Only the pass that drains the command buffer writes to the camera's output
#[derive(Component)]
pub struct Present;

pub fn present(app: &mut App, entity: Entity) -> Result<()> {
    graphics_mut!(app, entity).insert(Present);
    let result = close(app, entity);
    graphics_mut!(app, entity).remove::<Present>();
    result?;
    if matches!(
        app.world().get::<RenderTarget>(entity),
        Some(RenderTarget::Window(_))
    ) {
        settle(app);
    }
    Ok(())
}

/// End the current draw
pub fn end_draw(app: &mut App, entity: Entity) -> Result<()> {
    present(app, entity)?;
    crate::ci::after_end_draw(app, entity)
}

/// Do some work on the GPU to ensure that the render target texture is initialized and can be read
/// from/written to.
///
/// This is necessary on some platforms (notably macOS) to avoid issues with the first few frames of
/// rendering being corrupted or not appearing at all.
///
// TODO: why is metal particularly affected by this? can we remove this?
pub fn warmup(app: &mut App, entity: Entity) -> Result<()> {
    // an offscreen buffer starts transparent, like Processing's createGraphics
    let offscreen = matches!(
        app.world().get::<RenderTarget>(entity),
        Some(RenderTarget::Image(_))
    );
    let clear = if offscreen {
        Color::NONE
    } else {
        DEFAULT_CLEAR_COLOR
    };
    for _ in 0..3 {
        app.world_mut()
            .run_system_cached_with(
                record_command,
                (entity, DrawCommand::BackgroundColor(clear)),
            )
            .unwrap()?;
        present(app, entity)?;
        settle(app);
    }
    Ok(())
}

pub(crate) fn record_command(
    In((graphics_entity, cmd)): In<(Entity, DrawCommand)>,
    mut graphics_query: Query<&mut CommandBuffer>,
    mut closed: ResMut<crate::access::ClosedUsers>,
) -> Result<()> {
    let mut command_buffer = graphics_query
        .get_mut(graphics_entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    if command_buffer.push(cmd) {
        closed.clear();
    }
    Ok(())
}

pub struct ReadbackData {
    pub bytes: Vec<u8>,
    pub format: TextureFormat,
    pub width: u32,
    pub height: u32,
}

pub fn readback_raw(
    In((entity, texture)): In<(Entity, Texture)>,
    mut graphics_query: Query<&mut Graphics>,
    render_device: Res<RenderDevice>,
    render_queue: Res<RenderQueue>,
) -> Result<()> {
    let mut graphics = graphics_query
        .get_mut(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    let mut encoder = render_device.create_command_encoder(&CommandEncoderDescriptor::default());

    let px_size = pixel_size(graphics.texture_format)?;
    let padded_bytes_per_row =
        RenderDevice::align_copy_bytes_per_row(graphics.size.width as usize * px_size);

    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &graphics.readback_buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(
                    std::num::NonZero::<u32>::new(padded_bytes_per_row as u32)
                        .unwrap()
                        .into(),
                ),
                rows_per_image: None,
            },
        },
        graphics.size,
    );

    render_queue.submit(std::iter::once(encoder.finish()));

    let buffer_slice = graphics.readback_buffer.slice(..);

    let (s, r) = crossbeam_channel::bounded(1);

    buffer_slice.map_async(MapMode::Read, move |r| match r {
        Ok(r) => s.send(r).expect("Failed to send map update"),
        Err(err) => panic!("Failed to map buffer {err}"),
    });

    render_device
        .poll(PollType::wait_indefinitely())
        .expect("Failed to poll device for map async");

    r.recv().expect("Failed to receive the map_async message");

    let data = buffer_slice
        .get_mapped_range()
        .expect("Failed to get mapped range for readback")
        .to_vec();

    graphics.readback_buffer.unmap();

    // strip row padding
    let bytes_per_row = graphics.size.width as usize * px_size;
    let unpadded = if padded_bytes_per_row != bytes_per_row {
        data.chunks_exact(padded_bytes_per_row)
            .take(graphics.size.height as usize)
            .flat_map(|row| &row[..bytes_per_row])
            .copied()
            .collect()
    } else {
        data
    };

    graphics.pixels = Some(unpadded);
    graphics.dirty = None;
    Ok(())
}

pub fn update_region_write(
    In((entity, texture, x, y, width, height, data, px_size)): In<(
        Entity,
        Texture,
        u32,
        u32,
        u32,
        u32,
        Vec<u8>,
        u32,
    )>,
    graphics_query: Query<&Graphics>,
    render_queue: Res<RenderQueue>,
) -> Result<()> {
    let graphics = graphics_query
        .get(entity)
        .map_err(|_| ProcessingError::GraphicsNotFound)?;

    // bounds check
    if x + width > graphics.size.width || y + height > graphics.size.height {
        return Err(ProcessingError::InvalidArgument(format!(
            "Region ({}, {}, {}, {}) exceeds graphics bounds ({}, {})",
            x, y, width, height, graphics.size.width, graphics.size.height
        )));
    }
    let bytes_per_row = width * px_size;

    render_queue.write_texture(
        TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: Origin3d { x, y, z: 0 },
            aspect: Default::default(),
        },
        &data,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(bytes_per_row),
            rows_per_image: None,
        },
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    Ok(())
}

pub fn prepare_update_region(
    world: &World,
    entity: Entity,
    width: u32,
    height: u32,
    pixels: &[LinearRgba],
) -> Result<(Vec<u8>, u32)> {
    let expected_count = (width * height) as usize;
    if pixels.len() != expected_count {
        return Err(ProcessingError::InvalidArgument(format!(
            "Expected {} pixels for {}x{} region, got {}",
            expected_count,
            width,
            height,
            pixels.len()
        )));
    }

    let graphics = world
        .get::<Graphics>(entity)
        .ok_or(ProcessingError::GraphicsNotFound)?;
    let px_size = pixel_size(graphics.texture_format)? as u32;
    let data = pixels_to_bytes(pixels, graphics.texture_format)?;

    Ok((data, px_size))
}

#[derive(Resource, Debug, Clone, Reflect)]
pub struct RenderLayersManager {
    used: RenderLayers,
    next_free: usize,
}

impl Default for RenderLayersManager {
    fn default() -> Self {
        RenderLayersManager {
            used: RenderLayers::none(),
            next_free: 1,
        }
    }
}

impl RenderLayersManager {
    pub fn allocate(&mut self) -> RenderLayers {
        let layer = self.next_free;
        if layer >= Self::max_layer() {
            // if the user is hitting this limit, they are probably doing something wrong
            // as this is a very large number of layers that would likely cause serious
            // performance issues long before reaching this point
            panic!(
                "Exceeded maximum number of render layers, this should not happen. If you are seeing this message, please report a bug."
            );
        }

        self.used = self.used.clone().with(layer);

        self.next_free = (layer + 1..Self::max_layer())
            .find(|&l| !self.is_used(l))
            .unwrap_or(Self::max_layer());

        RenderLayers::none().with(layer)
    }

    pub fn free(&mut self, layers: RenderLayers) {
        for layer in layers.iter() {
            if layer == 0 {
                continue;
            }
            self.used = self.used.clone().without(layer);
            if layer < self.next_free {
                self.next_free = layer;
            }
        }
    }

    pub fn is_used(&self, layer: usize) -> bool {
        let single = RenderLayers::none().with(layer);
        self.used.intersects(&single)
    }

    const fn max_layer() -> usize {
        // an arbitrary limit, in theory we could keep going forever but
        // if we reach this point something is probably wrong
        4096
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_processing_projection() {
        let proj = ProcessingProjection {
            near: 0.1,
            far: 1000.0,
            ..ProcessingProjection::new(800.0, 600.0)
        };
        let clip_matrix = proj.get_clip_from_view();
        // reverse-z [0,1] depth: the near plane maps to 1 and the far plane to 0
        let ndc_z = |z_view: f32| {
            let c = clip_matrix * Vec4::new(0.0, 0.0, z_view, 1.0);
            c.z / c.w
        };
        assert!((ndc_z(-0.1) - 1.0).abs() < 1e-6);
        assert!(ndc_z(-1000.0).abs() < 1e-6);
    }

    #[test]
    fn test_layer_reservation() {
        let mut manager = RenderLayersManager::default();
        let layer1 = manager.allocate();
        let layer1_clone = layer1.clone();
        let layer2 = manager.allocate();
        assert_ne!(layer1, layer2);
        manager.free(layer1);
        let layer3 = manager.allocate();
        assert_eq!(layer1_clone, layer3);
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;

    /// Reverse-z like bevy's cameras: near maps to NDC 1, far to NDC 0, so GreaterEqual
    /// depth compares make nearer draws win.
    #[test]
    fn processing_projection_is_reverse_z() {
        let proj = ProcessingProjection::new(640.0, 360.0);
        let clip = proj.get_clip_from_view();
        let ndc = |z_view: f32| {
            let c = clip * Vec4::new(0.0, 0.0, z_view, 1.0);
            c.z / c.w
        };
        assert!((ndc(-proj.far) - 0.0).abs() < 1e-6);
        assert!((ndc(-proj.near) - 1.0).abs() < 1e-6);
        // the canvas plane (z = 0) sits between them and a layer toward the camera is "nearer"
        assert!(ndc(0.0) > ndc(-1.0) && ndc(0.0) < ndc(1.0));
        // top-left of the canvas maps to NDC (-1, 1)
        let corner = clip * Vec4::new(0.0, 0.0, 0.0, 1.0);
        assert!(
            (corner.x / corner.w + 1.0).abs() < 1e-6 && (corner.y / corner.w - 1.0).abs() < 1e-6
        );
    }

    /// 3D is the same y-down world: a point above the origin (negative y) projects to the top
    /// of the screen, +x stays on the right, and nearer points get a larger reverse-z depth.
    #[test]
    fn processing_perspective_is_y_down_reverse_z() {
        let proj = ProcessingPerspective {
            inner: PerspectiveProjection {
                fov: std::f32::consts::PI / 3.0,
                aspect_ratio: 16.0 / 9.0,
                near: 1.0,
                far: 1000.0,
                near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -1.0),
            },
            fit_canvas: true,
        };
        let clip = proj.get_clip_from_view();
        let ndc = |v: Vec3| {
            let c = clip * v.extend(1.0);
            c.truncate() / c.w
        };
        let up = ndc(Vec3::new(0.0, -10.0, -100.0));
        let right = ndc(Vec3::new(10.0, 0.0, -100.0));
        assert!(up.y > 0.0, "negative world y must be screen-up, got {up}");
        assert!(
            right.x > 0.0,
            "positive world x must be screen-right, got {right}"
        );
        assert!(ndc(Vec3::new(0.0, 0.0, -10.0)).z > ndc(Vec3::new(0.0, 0.0, -100.0)).z);
    }

    /// Processing reads `bottom` and `top` as heights above the view axis, in a y-down world.
    #[test]
    fn the_top_of_the_screen_shows_minus_top() {
        let bounds = || ViewBounds {
            left: -4.0,
            right: 4.0,
            bottom: 1.0,
            top: 3.0,
            near: 2.0,
            far: 100.0,
        };
        let mut world = World::new();
        let camera = world.spawn(Projection::default()).id();
        let screen_y = |world: &mut World, y: f32| {
            let clip = world
                .get::<Projection>(camera)
                .unwrap()
                .get_clip_from_view();
            let c = clip * Vec4::new(0.0, y, -2.0, 1.0);
            c.y / c.w
        };

        world
            .run_system_cached_with(ortho, (camera, bounds()))
            .unwrap()
            .unwrap();
        assert!((screen_y(&mut world, -3.0) - 1.0).abs() < 1e-5);
        assert!((screen_y(&mut world, -1.0) + 1.0).abs() < 1e-5);

        world
            .run_system_cached_with(frustum, (camera, bounds()))
            .unwrap()
            .unwrap();
        assert!((screen_y(&mut world, -3.0) - 1.0).abs() < 1e-5);
        assert!((screen_y(&mut world, -1.0) + 1.0).abs() < 1e-5);
    }

    #[test]
    fn a_centered_frustum_is_the_perspective_projection() {
        let fov = std::f32::consts::PI / 3.0;
        let (near, aspect) = (2.0, 1.5);
        let half_height = near * (fov / 2.0).tan();
        let frustum = ProcessingFrustum {
            left: -half_height * aspect,
            right: half_height * aspect,
            bottom: -half_height,
            top: half_height,
            near,
            far: 1000.0,
        };
        let perspective = ProcessingPerspective {
            inner: PerspectiveProjection {
                fov,
                aspect_ratio: aspect,
                near,
                far: 1000.0,
                near_clip_plane: Vec4::new(0.0, 0.0, -1.0, -near),
            },
            fit_canvas: false,
        };
        let difference = frustum.get_clip_from_view() - perspective.get_clip_from_view();
        assert!(difference.to_cols_array().iter().all(|d| d.abs() < 1e-5));
    }

    #[test]
    fn a_frustum_window_fills_the_screen() {
        let frustum = ProcessingFrustum {
            left: 1.0,
            right: 3.0,
            bottom: -2.0,
            top: -1.0,
            near: 4.0,
            far: 100.0,
        };
        let clip = frustum.get_clip_from_view();
        let ndc = |x: f32, y: f32, scale: f32| {
            let c = clip * Vec4::new(x * scale, y * scale, -4.0 * scale, 1.0);
            c.truncate() / c.w
        };
        // the window's corners reach the screen's, at any distance; `bottom` is the screen top
        for scale in [1.0, 7.0] {
            let top_left = ndc(1.0, -2.0, scale);
            let bottom_right = ndc(3.0, -1.0, scale);
            assert!((top_left.truncate() - Vec2::new(-1.0, 1.0)).length() < 1e-5);
            assert!((bottom_right.truncate() - Vec2::new(1.0, -1.0)).length() < 1e-5);
        }
        // reverse-z: the near plane is depth 1
        assert!((ndc(2.0, -1.5, 1.0).z - 1.0).abs() < 1e-5);
    }
}
