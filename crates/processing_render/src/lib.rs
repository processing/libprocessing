#![allow(clippy::module_inception)]

pub(crate) mod access;
pub mod asset;
pub mod camera;
pub mod ci;
pub mod color;
pub mod compute;
pub(crate) mod compute_camera;
pub(crate) mod destroy;
pub mod geometry;
pub mod gltf;
pub mod graphics;
pub mod image;
pub mod light;
pub mod material;
pub mod model;
pub mod monitor;
pub mod particles;
pub mod render;
pub mod shader_property;
pub mod shader_value;
pub mod surface;
pub mod svg;
pub mod text;
pub mod time;
pub mod transform;
pub(crate) mod visibility;

pub use particles::algebra::{
    GEN_GAUSSIAN, GEN_SIGNED, GEN_UNIFORM, MAP_ABS, MAP_AFFINE, MAP_CLAMP, MAP_EQ, MAP_FLOOR,
    MAP_GEQ, MAP_GREATER, MAP_LEQ, MAP_LESS, MAP_LIMIT, MAP_NEGATE, MAP_NEQ, MAP_NORMALIZE,
    MAP_SQRT, MAP_SQUARE, REDUCE_LENGTH, REDUCE_MAX, REDUCE_MEAN, REDUCE_MIN, REDUCE_SUM,
    REDUCE_SUMSQ, combine, extract, generate, lookup, map, mix, pack, reduce_components,
};
pub use particles::compact::compact;
pub use particles::grid::{Grid, GridParams, grid_build, grid_create, grid_destroy, grid_get};
pub use particles::neighbors::{
    particles_find_neighbors, particles_neighbor_lists, particles_neighbor_reduce,
};
pub use particles::reduce::{REDUCE_OP_MAX, REDUCE_OP_MIN, REDUCE_OP_SUM, reduce};
pub use particles::sort::bitonic_sort_by_key;
pub use particles::{
    BOUNDS_CLAMP, BOUNDS_REFLECT, BOUNDS_SOFT, BOUNDS_WRAP, COMBINE_ADD, COMBINE_DIV, COMBINE_MAX,
    COMBINE_MIN, COMBINE_MUL, COMBINE_POW, COMBINE_SUB, FALLOFF_CONST, FALLOFF_CUBIC,
    FALLOFF_INVERSE, FALLOFF_INVERSE_SQUARE, FALLOFF_LINEAR, FALLOFF_QUADRATIC, FALLOFF_SMOOTHSTEP,
    ScatterKind, geometry_bounds, particles_apply, particles_attribute_add, particles_attributes,
    particles_buffer, particles_capacity, particles_connectivity_indirect, particles_create,
    particles_create_from_geometry, particles_destroy, particles_emit, particles_emit_gpu,
    particles_ensure_attribute, particles_gather, particles_kernel_age,
    particles_kernel_attr_combine, particles_kernel_attr_linear, particles_kernel_attr_lookup1d,
    particles_kernel_attr_lookup2d, particles_kernel_attr_mix, particles_kernel_attract,
    particles_kernel_bounds_box, particles_kernel_bounds_geometry, particles_kernel_bounds_sphere,
    particles_kernel_drag, particles_kernel_field, particles_kernel_force,
    particles_kernel_impulse, particles_kernel_integrate, particles_kernel_noise,
    particles_kernel_orient, particles_kernel_transform, particles_kernel_vortex,
    particles_reset_indices, particles_scatter_create, particles_scatter_kernel,
    particles_scatter_volume_create, particles_set_connectivity, prefix_sum_u32,
};

use bevy::{
    asset::AssetEventSystems,
    prelude::*,
    render::render_resource::{Extent3d, TextureFormat},
};
use processing_core::app_mut;
use processing_core::error;

use crate::geometry::{AttributeFormat, AttributeValue};
use crate::render::command::DrawCommand;

/// Registers one of the renderer's own shaders under `$handle` while the app is built.
macro_rules! internal_shader {
    ($app:expr, $handle:expr, $path:literal) => {{
        let _ = $app
            .world_mut()
            .resource_mut::<bevy::asset::Assets<bevy::shader::Shader>>()
            .insert(
                $handle.id(),
                bevy::shader::Shader::from_wesl(
                    include_str!($path),
                    // named as an embedded asset, so the module resolves as `crate::module::file`
                    format!("embedded://{}/{}", module_path!().replace("::", "/"), $path),
                ),
            );
    }};
}
pub(crate) use internal_shader;

pub struct ProcessingRenderPlugin;

/// Runs on the main world once extraction has captured the update, before the render world draws it.
#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Extracted;

impl Plugin for ProcessingRenderPlugin {
    fn build(&self, app: &mut App) {
        use render::material::{add_custom_materials, add_processing_materials};
        use render::{activate_cameras, unqueue};

        app.init_resource::<time::ProcessingFrame>();
        app.init_resource::<time::ProcessingFrameRate>();
        app.init_resource::<time::ProcessingFrameTime>();
        // sketch time is wall time: no 250ms cap on a slow or paused frame
        app.insert_resource(Time::<Virtual>::from_max_delta(std::time::Duration::MAX));

        app.add_plugins((
            image::ImagePlugin,
            graphics::GraphicsPlugin,
            surface::SurfacePlugin,
            geometry::GeometryPlugin,
            light::LightPlugin,
            material::ProcessingMaterialPlugin,
            bevy::pbr::wireframe::WireframePlugin::default(),
            material::custom::CustomMaterialPlugin,
            compute::ComputePlugin,
            particles::ParticlesPlugin,
            render::filter::FilterPlugin,
            camera::OrbitCameraPlugin,
            bevy::camera_controller::free_camera::FreeCameraPlugin,
            bevy::camera_controller::pan_camera::PanCameraPlugin,
            text::font::TextPlugin,
        ))
        .add_plugins(compute_camera::ComputeCameraPlugin)
        .add_plugins(visibility::LayerVisibilityPlugin)
        .add_plugins(render::line::LineMaterialPlugin)
        .add_plugins(ci::CiPlugin);

        // Processing strokes every edge of a shape, so the wireframe pass never culls
        app.insert_resource(bevy::pbr::wireframe::WireframeConfig {
            cull_mode: None,
            ..Default::default()
        });

        app.init_resource::<graphics::QueueOrder>()
            .init_resource::<access::QueuedAccess>()
            .init_resource::<access::AssetOwners>()
            .init_resource::<access::ClosedUsers>()
            .init_resource::<compute::PendingUploads>()
            .init_resource::<render::pool::BatchMaterials>()
            .add_systems(First, (activate_cameras, access::forget_closed_users))
            .add_systems(Last, (unqueue, particles::hide_draws))
            .init_schedule(Extracted)
            .add_systems(
                Extracted,
                (
                    compute::invalidate_gpu_writes,
                    render::despawn_retired,
                    destroy::destroy_pending,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    add_processing_materials,
                    add_custom_materials,
                    particles::material::add_particles_materials,
                )
                    .chain()
                    .before(AssetEventSystems),
            );
    }

    fn finish(&self, app: &mut App) {
        let render_app = app.sub_app_mut(bevy::render::RenderApp);
        let mut extract = render_app.take_extract();
        render_app.set_extract(move |main, render| {
            if let Some(extract) = extract.as_mut() {
                extract(main, render);
            }
            main.run_schedule(Extracted);
        });
    }
}

/// Create a WebGPU surface from a macOS NSWindow handle.
#[cfg(target_os = "macos")]
pub fn surface_create_macos(
    window_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_macos,
                (window_handle, width, height, scale_factor, transparent),
            )
            .unwrap()
    })
}

/// Create a WebGPU surface from an iOS UIView handle.
#[cfg(target_os = "ios")]
pub fn surface_create_ios(
    window_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_ios,
                (window_handle, width, height, scale_factor, transparent),
            )
            .unwrap()
    })
}

/// Create a WebGPU surface from a Windows HWND handle.
#[cfg(target_os = "windows")]
pub fn surface_create_windows(
    window_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_windows,
                (window_handle, width, height, scale_factor, transparent),
            )
            .unwrap()
    })
}

/// Create a WebGPU surface from a Wayland window and display handle.
#[cfg(all(target_os = "linux", feature = "wayland"))]
pub fn surface_create_wayland(
    window_handle: u64,
    display_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_wayland,
                (
                    window_handle,
                    display_handle,
                    width,
                    height,
                    scale_factor,
                    transparent,
                ),
            )
            .unwrap()
    })
}

/// Create a WebGPU surface from an X11 window and display handle.
#[cfg(all(target_os = "linux", feature = "x11"))]
pub fn surface_create_x11(
    window_handle: u64,
    display_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_x11,
                (
                    window_handle,
                    display_handle,
                    width,
                    height,
                    scale_factor,
                    transparent,
                ),
            )
            .unwrap()
    })
}

/// Create a WebGPU surface on Linux, auto-detecting Wayland vs. X11 from the
/// environment.
#[cfg(target_os = "linux")]
pub fn surface_create_linux(
    window_handle: u64,
    display_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    // prefer wayland, since x11 may also be available under xwayland
    let nonempty = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let is_wayland = nonempty("WAYLAND_DISPLAY") || nonempty("WAYLAND_SOCKET");

    #[cfg(all(feature = "wayland", feature = "x11"))]
    {
        if is_wayland {
            surface_create_wayland(
                window_handle,
                display_handle,
                width,
                height,
                scale_factor,
                transparent,
            )
        } else {
            surface_create_x11(
                window_handle,
                display_handle,
                width,
                height,
                scale_factor,
                transparent,
            )
        }
    }
    #[cfg(all(feature = "wayland", not(feature = "x11")))]
    {
        let _ = is_wayland;
        surface_create_wayland(
            window_handle,
            display_handle,
            width,
            height,
            scale_factor,
            transparent,
        )
    }
    #[cfg(all(not(feature = "wayland"), feature = "x11"))]
    {
        let _ = is_wayland;
        surface_create_x11(
            window_handle,
            display_handle,
            width,
            height,
            scale_factor,
            transparent,
        )
    }
    #[cfg(not(any(feature = "wayland", feature = "x11")))]
    {
        let _ = (
            window_handle,
            display_handle,
            width,
            height,
            scale_factor,
            transparent,
            is_wayland,
        );
        Err(processing_core::error::ProcessingError::InvalidArgument(
            "libprocessing was built without `wayland` or `x11` features".into(),
        ))
    }
}

/// Create a WebGPU surface from a web canvas element pointer.
#[cfg(target_arch = "wasm32")]
pub fn surface_create_web(
    window_handle: u64,
    width: u32,
    height: u32,
    scale_factor: f32,
    transparent: bool,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                surface::create_surface_web,
                (window_handle, width, height, scale_factor, transparent),
            )
            .unwrap()
    })
}

pub fn surface_create_offscreen(
    width: u32,
    height: u32,
    scale_factor: f32,
    texture_format: TextureFormat,
) -> error::Result<Entity> {
    app_mut(|app| {
        let (size, data, texture_format) =
            surface::prepare_offscreen(width, height, scale_factor, texture_format)?;
        let world = app.world_mut();
        let image_entity = world
            .run_system_cached_with(image::create, (size, data, texture_format))
            .unwrap();
        world.entity_mut(image_entity).insert(surface::Surface);
        Ok(image_entity)
    })
}

/// Create a WebGPU surface from a canvas element ID
#[cfg(target_arch = "wasm32")]
pub fn surface_create_from_canvas(
    canvas_id: &str,
    width: u32,
    height: u32,
) -> error::Result<Entity> {
    use wasm_bindgen::JsCast;
    use web_sys::HtmlCanvasElement;

    // find the canvas element
    let web_window = web_sys::window().ok_or(error::ProcessingError::InvalidWindowHandle)?;
    let document = web_window
        .document()
        .ok_or(error::ProcessingError::InvalidWindowHandle)?;
    let canvas = document
        .get_element_by_id(canvas_id)
        .ok_or(error::ProcessingError::InvalidWindowHandle)?
        .dyn_into::<HtmlCanvasElement>()
        .map_err(|_| error::ProcessingError::InvalidWindowHandle)?;

    // box and leak the canvas to ensure the pointer remains valid
    // TODO: this is maybe gross, let's find a better way to manage the lifetime
    let canvas_box = Box::new(canvas);
    let canvas_ptr = Box::into_raw(canvas_box) as u64;

    // TODO: not sure if this is right to force here
    let scale_factor = 1.0;

    surface_create_web(canvas_ptr, width, height, scale_factor, false)
}

pub fn surface_destroy(surface_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        destroy::request(
            app.world_mut(),
            surface_entity,
            destroy::DestroyKind::Surface,
        )
    })
}

/// Destroys a window's surface and the graphics drawing to it, then renders, so the GPU has
/// released the window before its host closes it.
pub fn surface_close(surface_entity: Entity) -> error::Result<()> {
    let graphics = app_mut(|app| {
        Ok(app
            .world()
            .get::<graphics::SurfaceOwner>(surface_entity)
            .map(|owner| owner.graphics()))
    })?;
    if let Some(graphics) = graphics {
        graphics_destroy(graphics)?;
    }
    match surface_destroy(surface_entity) {
        Ok(()) | Err(error::ProcessingError::SurfaceNotFound) => {}
        Err(error) => return Err(error),
    }
    app_mut(|app| {
        graphics::pump(app);
        Ok(())
    })
}

/// How many times a graphics has been drawn or written to; it changes when its picture may have.
pub fn graphics_changes(graphics_entity: Entity) -> error::Result<u64> {
    app_mut(|app| graphics::changes(app, graphics_entity))
}

/// How many times an object and everything it reads from may have been written. The list differs
/// from an earlier one when the object's contents may have changed.
pub fn changes(entity: Entity) -> error::Result<Vec<(Entity, u64)>> {
    app_mut(|app| Ok(access::changes(app.world(), entity)))
}

/// Update window size when resized.
pub fn surface_resize(graphics_entity: Entity, width: u32, height: u32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(surface::resize, (graphics_entity, width, height))
            .unwrap()
    })
}

pub fn surface_set_pixel_density(entity: Entity, density: f32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(surface::set_pixel_density, (entity, density))
            .unwrap()
    })
}

pub fn surface_set_title(entity: Entity, title: String) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_title, (entity, title))
            .unwrap()
    })
}

pub fn surface_position(entity: Entity) -> error::Result<bevy::math::IVec2> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::position, entity)
            .unwrap())
    })
}

pub fn surface_set_position(entity: Entity, x: i32, y: i32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_position, (entity, x, y))
            .unwrap()
    })
}

pub fn surface_set_visible(entity: Entity, visible: bool) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_visible, (entity, visible))
            .unwrap()
    })
}

pub fn surface_set_resizable(entity: Entity, resizable: bool) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_resizable, (entity, resizable))
            .unwrap()
    })
}

pub fn surface_set_decorated(entity: Entity, decorated: bool) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_decorated, (entity, decorated))
            .unwrap()
    })
}

pub fn surface_set_window_level(
    entity: Entity,
    level: bevy::window::WindowLevel,
) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_window_level, (entity, level))
            .unwrap()
    })
}

pub fn surface_set_window_mode(
    entity: Entity,
    mode: bevy::window::WindowMode,
) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_window_mode, (entity, mode))
            .unwrap()
    })
}

pub fn surface_set_opacity(entity: Entity, opacity: f32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::set_opacity, (entity, opacity))
            .unwrap()
    })
}

pub fn surface_iconify(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::iconify, entity)
            .unwrap()
    })
}

pub fn surface_restore(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::restore, entity)
            .unwrap()
    })
}

pub fn surface_maximize(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::maximize, entity)
            .unwrap()
    })
}

pub fn surface_focus(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::focus, entity)
            .unwrap()
    })
}

pub fn surface_position_on_monitor(
    surface: Entity,
    monitor: Entity,
    x: i32,
    y: i32,
) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::position_on_monitor, (surface, monitor, x, y))
            .unwrap()
    })
}

pub fn surface_center_on_monitor(surface: Entity, monitor: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(surface::center_on_monitor, (surface, monitor))
            .unwrap()
    })
}

/// Create a new graphics surface for rendering.
pub fn graphics_create(
    surface_entity: Entity,
    width: u32,
    height: u32,
    texture_format: TextureFormat,
) -> error::Result<Entity> {
    app_mut(|app| -> error::Result<Entity> {
        let entity = app
            .world_mut()
            .run_system_cached_with(
                graphics::create,
                (width, height, surface_entity, texture_format),
            )
            .unwrap()?;

        graphics::warmup(app, entity)?;
        Ok(entity)
    })
}

/// Begin a new draw pass for the graphics surface.
pub fn graphics_begin_draw(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::begin_draw(app, graphics_entity))
}

/// Flush current pending draw commands to the graphics surface.
pub fn graphics_flush(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::flush(app, graphics_entity))
}

/// Flush only if draws or `set` pixels are pending, for sampling the graphics as an image.
pub fn graphics_flush_pending(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::flush_pending(app, graphics_entity))
}

/// Present the current frame to the surface.
pub fn graphics_present(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::present(app, graphics_entity))
}

/// End the current draw pass for the graphics surface.
pub fn graphics_end_draw(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::end_draw(app, graphics_entity))
}

/// Apply a filter to a graphics canvas.
pub fn graphics_apply_filter(graphics_entity: Entity, filter_entity: Entity) -> error::Result<()> {
    app_mut(|app| graphics::apply_filter(app, graphics_entity, filter_entity))
}

pub fn filter_create(shader_entity: Entity) -> error::Result<Entity> {
    app_mut(|app| render::filter::create(app, shader_entity))
}

pub fn filter_set(
    entity: Entity,
    name: impl Into<String>,
    value: shader_value::ShaderValue,
) -> error::Result<()> {
    shader_set(entity, name, value)
}

pub fn filter_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(render::filter::destroy, entity)
            .unwrap()
    })
}

fn builtin_filter(source: &'static str, passes: u32) -> error::Result<Entity> {
    builtin_filter_or_new(source, passes).map(|(filter, _)| filter)
}

/// A built-in filter, and whether this call created it.
fn builtin_filter_or_new(source: &'static str, passes: u32) -> error::Result<(Entity, bool)> {
    app_mut(|app| {
        if let Some(&filter) = app
            .world()
            .resource::<render::filter::FilterRegistry>()
            .builtins
            .get(source)
        {
            return Ok((filter, false));
        }
        let shader = app
            .world_mut()
            .run_system_cached_with(material::custom::create_shader, source.to_string())
            .unwrap()?;
        let filter = render::filter::create(app, shader)?;
        if passes != 1 {
            app.world_mut()
                .run_system_cached_with(render::filter::set_passes, (filter, passes))
                .unwrap()?;
        }
        app.world_mut()
            .resource_mut::<render::filter::FilterRegistry>()
            .builtins
            .insert(source, filter);
        Ok((filter, true))
    })
}

macro_rules! builtin_filter {
    ($name:ident, $src:ident) => {
        #[doc = concat!("The built-in `", stringify!($src), "` filter.")]
        pub fn $name() -> error::Result<Entity> {
            builtin_filter(render::filter::builtin::$src, 1)
        }
    };
}

builtin_filter!(filter_invert, INVERT);
builtin_filter!(filter_gray, GRAY);
builtin_filter!(filter_posterize, POSTERIZE);
builtin_filter!(filter_opaque, OPAQUE);
builtin_filter!(filter_erode, ERODE);
builtin_filter!(filter_dilate, DILATE);
builtin_filter!(filter_composite, COMPOSITE);
builtin_filter!(filter_feedback, FEEDBACK);
builtin_filter!(filter_copy_region, COPY_REGION);

/// The built-in `THRESHOLD` filter; its level starts at 0.5.
pub fn filter_threshold() -> error::Result<Entity> {
    let (filter, created) = builtin_filter_or_new(render::filter::builtin::THRESHOLD, 1)?;
    if created {
        filter_set(filter, "level", shader_value::ShaderValue::Float(0.5))?;
    }
    Ok(filter)
}

pub fn filter_set_passes(entity: Entity, passes: u32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(render::filter::set_passes, (entity, passes))
            .unwrap()
    })
}

pub fn filter_blur() -> error::Result<Entity> {
    builtin_filter(render::filter::builtin::BLUR, 2)
}

/// The GPU and driver the sketch renders with.
#[derive(Clone, Debug)]
pub struct RendererInfo {
    pub name: String,
    pub backend: String,
    pub device_type: String,
    pub driver: String,
    pub driver_info: String,
    pub vendor: u32,
    pub device: u32,
}

pub fn renderer_info() -> error::Result<RendererInfo> {
    app_mut(|app| {
        let info = app
            .world()
            .get_resource::<bevy::render::renderer::RenderAdapterInfo>()
            .ok_or(error::ProcessingError::AppAccess)?;
        Ok(RendererInfo {
            name: info.name.clone(),
            backend: info.backend.to_string(),
            device_type: format!("{:?}", info.device_type),
            driver: info.driver.clone(),
            driver_info: info.driver_info.clone(),
            vendor: info.vendor,
            device: info.device,
        })
    })
}

/// Destroy the graphics surface and free its resources.
pub fn graphics_destroy(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        if let Some(mut buffer) = app
            .world_mut()
            .get_mut::<render::command::CommandBuffer>(graphics_entity)
        {
            buffer.clear();
        }
        destroy::request(
            app.world_mut(),
            graphics_entity,
            destroy::DestroyKind::Graphics,
        )
    })
}

/// Read back raw pixel data from the graphics surface.
pub fn graphics_readback_raw(graphics_entity: Entity) -> error::Result<graphics::ReadbackData> {
    app_mut(|app| graphics::read_pixels(app, graphics_entity))
}

/// Read back pixel data from the graphics surface as LinearRgba.
pub fn graphics_readback(graphics_entity: Entity) -> error::Result<Vec<LinearRgba>> {
    let raw = graphics_readback_raw(graphics_entity)?;
    let px_size = image::pixel_size(raw.format)?;
    let padded_bytes_per_row = raw.width as usize * px_size;
    image::bytes_to_pixels(
        &raw.bytes,
        raw.format,
        raw.width,
        raw.height,
        padded_bytes_per_row,
    )
}

/// Update the graphics surface with new pixel data.
pub fn graphics_update(graphics_entity: Entity, pixels: &[LinearRgba]) -> error::Result<()> {
    app_mut(|app| {
        let size = app
            .world()
            .get::<graphics::Graphics>(graphics_entity)
            .ok_or(error::ProcessingError::GraphicsNotFound)?
            .size;
        graphics::write_region(app, graphics_entity, 0, 0, size.width, size.height, pixels)
    })
}

/// A new image of the logical block at (`x`, `y`) of the surface.
pub fn graphics_get_region(
    graphics_entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
) -> error::Result<Entity> {
    app_mut(|app| graphics::get_region(app, graphics_entity, x, y, width, height))
}

/// Update a region of the graphics surface with new pixel data.
/// The pixel at logical (`x`, `y`); `None` outside the surface, where Processing's `get` is
/// transparent black
pub fn graphics_get_pixel(
    graphics_entity: Entity,
    x: i64,
    y: i64,
) -> error::Result<Option<LinearRgba>> {
    app_mut(|app| graphics::get_pixel(app, graphics_entity, x, y))
}

/// Set the pixel at logical (`x`, `y`); outside the surface it is dropped.
pub fn graphics_set_pixel(
    graphics_entity: Entity,
    x: i64,
    y: i64,
    color: LinearRgba,
) -> error::Result<()> {
    app_mut(|app| graphics::set_pixel(app, graphics_entity, x, y, color))
}

/// Write a block of physical pixels at (`x`, `y`); parts outside the surface are dropped.
pub fn graphics_update_region(
    graphics_entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    pixels: &[LinearRgba],
) -> error::Result<()> {
    app_mut(|app| graphics::write_region(app, graphics_entity, x, y, width, height, pixels))
}

/// Set the color mode for a graphics entity.
pub fn graphics_set_color_mode(
    graphics_entity: Entity,
    mode: color::ColorMode,
) -> error::Result<()> {
    mode.validate()?;
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        let mut entity = app
            .world_mut()
            .get_entity_mut(graphics_entity)
            .map_err(|_| error::ProcessingError::GraphicsNotFound)?;
        if let Some(mut cm) = entity.get_mut::<color::ColorMode>() {
            *cm = mode;
        }
        Ok(())
    })
}

/// Get the color mode for a graphics entity.
pub fn graphics_get_color_mode(graphics_entity: Entity) -> error::Result<color::ColorMode> {
    app_mut(|app| {
        app.world()
            .get::<color::ColorMode>(graphics_entity)
            .copied()
            .ok_or(error::ProcessingError::GraphicsNotFound)
    })
}

/// Record a drawing command for a window
pub fn graphics_record_command(graphics_entity: Entity, cmd: DrawCommand) -> error::Result<()> {
    // no system dispatch: called once per draw command
    app_mut(|app| {
        if let Some(what) = cmd.unrecordable()
            && app
                .world()
                .get::<geometry::RecordingInto>(graphics_entity)
                .is_some()
        {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "{what} cannot be recorded into a geometry"
            )));
        }
        if let DrawCommand::Particles {
            particles,
            geometry: Some(_),
            ..
        } = &cmd
        {
            access::prepared_read(app, *particles)?;
        }
        let changed = app
            .world_mut()
            .get_mut::<render::command::CommandBuffer>(graphics_entity)
            .ok_or(error::ProcessingError::GraphicsNotFound)?
            .push(cmd);
        if changed {
            access::dependencies_changed(app.world_mut());
        }
        Ok(())
    })
}

/// Stores the draws that follow in `geometry`, or in a new one, instead of drawing them.
pub fn graphics_begin_geometry(
    graphics_entity: Entity,
    geometry: Option<Entity>,
) -> error::Result<Entity> {
    let recording = app_mut(|app| {
        Ok(app
            .world()
            .get::<geometry::RecordingInto>(graphics_entity)
            .is_some())
    })?;
    if recording {
        return Err(error::ProcessingError::InvalidArgument(
            "a geometry is already being recorded".to_string(),
        ));
    }
    let geometry = match geometry {
        Some(geometry) => geometry,
        None => geometry_create(geometry::Topology::TriangleList)?,
    };
    graphics_record_command(graphics_entity, DrawCommand::BeginGeometry(geometry))?;
    app_mut(|app| {
        app.world_mut()
            .get_entity_mut(graphics_entity)
            .map_err(|_| error::ProcessingError::GraphicsNotFound)?
            .insert(geometry::RecordingInto(geometry));
        Ok(geometry)
    })
}

/// Ends the recording and returns its geometry, which then holds what was drawn.
pub fn graphics_end_geometry(graphics_entity: Entity) -> error::Result<Entity> {
    let geometry = app_mut(|app| {
        app.world_mut()
            .get_entity_mut(graphics_entity)
            .map_err(|_| error::ProcessingError::GraphicsNotFound)?
            .take::<geometry::RecordingInto>()
            .map(|recording| recording.0)
            .ok_or_else(|| {
                error::ProcessingError::InvalidArgument("no geometry is being recorded".to_string())
            })
    })?;
    graphics_record_command(graphics_entity, DrawCommand::EndGeometry)?;
    app_mut(|app| graphics::close(app, graphics_entity))?;
    Ok(geometry)
}

pub fn graphics_mode_3d(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(graphics::mode_3d, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_mode_2d(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(graphics::mode_2d, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_orbit_camera(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(camera::enable_orbit_camera, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_free_camera(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(camera::enable_free_camera, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_pan_camera(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(camera::enable_pan_camera, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_disable_camera_controller(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(camera::disable_camera_controller, graphics_entity)
            .unwrap()
    })
}

pub fn camera_set_distance(entity: Entity, distance: f32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::set_distance, (entity, distance))
            .unwrap()
    })
}

pub fn camera_set_center(entity: Entity, center: Vec3) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::set_center, (entity, center))
            .unwrap()
    })
}

pub fn camera_set_min_distance(entity: Entity, min: f32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::set_min_distance, (entity, min))
            .unwrap()
    })
}

pub fn camera_set_max_distance(entity: Entity, max: f32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::set_max_distance, (entity, max))
            .unwrap()
    })
}

pub fn camera_set_speed(entity: Entity, speed: f32) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::set_speed, (entity, speed))
            .unwrap()
    })
}

pub fn camera_reset(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::flush(app, entity)?;
        app.world_mut()
            .run_system_cached_with(camera::reset_camera, entity)
            .unwrap()
    })
}

/// The `mode_3d()` view of this graphics at its current size.
pub fn graphics_view_defaults(graphics_entity: Entity) -> error::Result<graphics::ViewDefaults> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(graphics::view_defaults, graphics_entity)
            .unwrap()
    })
}

/// `aspect_ratio: None` follows the canvas, including later resizes.
pub fn graphics_perspective(
    graphics_entity: Entity,
    fov: f32,
    aspect_ratio: Option<f32>,
    near: f32,
    far: f32,
    near_clip_plane: Vec4,
) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        let canvas_aspect = app
            .world_mut()
            .run_system_cached_with(graphics::view_defaults, graphics_entity)
            .unwrap()?
            .aspect;
        app.world_mut()
            .run_system_cached_with(
                graphics::perspective,
                (
                    graphics_entity,
                    PerspectiveProjection {
                        fov,
                        aspect_ratio: aspect_ratio.unwrap_or(canvas_aspect),
                        near,
                        far,
                        near_clip_plane,
                    },
                    aspect_ratio.is_none(),
                ),
            )
            .unwrap()
    })
}

/// Whether the draws that follow are hidden by what is in front of them.
pub fn graphics_depth_test(graphics_entity: Entity, value: bool) -> error::Result<()> {
    graphics_set_depth(graphics_entity, |depth| &mut depth.test, value)
}

/// Whether the draws that follow hide what is drawn behind them afterwards.
pub fn graphics_depth_write(graphics_entity: Entity, value: bool) -> error::Result<()> {
    graphics_set_depth(graphics_entity, |depth| &mut depth.write, value)
}

fn graphics_set_depth(
    graphics_entity: Entity,
    field: fn(&mut render::material::Depth) -> &mut bool,
    value: bool,
) -> error::Result<()> {
    app_mut(|app| {
        let mut state = app
            .world_mut()
            .get_mut::<render::RenderState>(graphics_entity)
            .ok_or(error::ProcessingError::GraphicsNotFound)?;
        if *field(&mut state.depth) == value {
            return Ok(());
        }
        // the draws so far keep the depth state they were made with
        graphics::flush_pending(app, graphics_entity)?;
        if let Some(mut state) = app
            .world_mut()
            .get_mut::<render::RenderState>(graphics_entity)
        {
            *field(&mut state.depth) = value;
        }
        Ok(())
    })
}

/// A perspective view through the window `left..right`, `bottom..top` at distance `near`.
#[allow(clippy::too_many_arguments)]
pub fn graphics_frustum(
    graphics_entity: Entity,
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(
                graphics::frustum,
                (
                    graphics_entity,
                    graphics::ViewBounds {
                        left,
                        right,
                        bottom,
                        top,
                        near,
                        far,
                    },
                ),
            )
            .unwrap()
    })
}

#[allow(clippy::too_many_arguments)]
pub fn graphics_ortho(
    graphics_entity: Entity,
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
    near: f32,
    far: f32,
) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(
                graphics::ortho,
                (
                    graphics_entity,
                    graphics::ViewBounds {
                        left,
                        right,
                        bottom,
                        top,
                        near,
                        far,
                    },
                ),
            )
            .unwrap()
    })
}

pub fn graphics_world_from_screen(
    graphics_entity: Entity,
    sx: f32,
    sy: f32,
    depth: f32,
) -> error::Result<Vec3> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                graphics::world_from_screen,
                (graphics_entity, sx, sy, depth),
            )
            .unwrap()
    })
}

pub fn graphics_bloom(
    graphics_entity: Entity,
    intensity: f32,
    threshold: f32,
) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(graphics::bloom, (graphics_entity, intensity, threshold))
            .unwrap()
    })
}

pub fn graphics_no_bloom(graphics_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(graphics::no_bloom, graphics_entity)
            .unwrap()
    })
}

pub fn graphics_tonemapping(
    graphics_entity: Entity,
    tonemapping: bevy::core_pipeline::tonemapping::Tonemapping,
) -> error::Result<()> {
    app_mut(|app| {
        graphics::close(app, graphics_entity)?;
        app.world_mut()
            .run_system_cached_with(graphics::set_tonemapping, (graphics_entity, tonemapping))
            .unwrap()
    })
}

pub fn graphics_no_tonemapping(graphics_entity: Entity) -> error::Result<()> {
    graphics_tonemapping(
        graphics_entity,
        bevy::core_pipeline::tonemapping::Tonemapping::None,
    )
}

pub fn transform_set_position(entity: Entity, position: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::set_position, (entity, position))
            .unwrap()
    })
}

pub fn transform_translate(entity: Entity, offset: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::translate, (entity, offset))
            .unwrap()
    })
}

pub fn transform_set_rotation(entity: Entity, euler: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::set_rotation, (entity, euler))
            .unwrap()
    })
}

pub fn transform_rotate_x(entity: Entity, angle: f32) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::rotate_x, (entity, angle))
            .unwrap()
    })
}

pub fn transform_rotate_y(entity: Entity, angle: f32) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::rotate_y, (entity, angle))
            .unwrap()
    })
}

pub fn transform_rotate_z(entity: Entity, angle: f32) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::rotate_z, (entity, angle))
            .unwrap()
    })
}

pub fn transform_rotate_axis(entity: Entity, angle: f32, axis: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::rotate_axis, (entity, angle, axis))
            .unwrap()
    })
}

pub fn transform_set_scale(entity: Entity, scale: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::set_scale, (entity, scale))
            .unwrap()
    })
}

pub fn transform_scale(entity: Entity, factor: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::scale, (entity, factor))
            .unwrap()
    })
}

pub fn transform_look_at(entity: Entity, target: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::look_at, (entity, target))
            .unwrap()
    })
}

/// Position the camera at `eye`, looking at `center` with the given `up`.
pub fn graphics_camera(entity: Entity, eye: Vec3, center: Vec3, up: Vec3) -> error::Result<()> {
    app_mut(|app| {
        // draws queued so far keep the view they were issued under
        graphics::close(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::camera, (entity, eye, center, up))
            .unwrap()
    })
}

/// The current model matrix, after the draws so far.
pub fn graphics_get_matrix(entity: Entity) -> error::Result<Mat4> {
    app_mut(|app| graphics::get_matrix(app.world_mut(), entity))
}

/// Map a point from the current model space to world space (modelX/Y/Z).
pub fn graphics_model_point(entity: Entity, point: Vec3) -> error::Result<Vec3> {
    app_mut(|app| graphics::model_point(app.world_mut(), entity, point))
}

/// Map a point from the current model space to screen space (screenX/Y/Z).
pub fn graphics_screen_point(entity: Entity, point: Vec3) -> error::Result<Vec3> {
    app_mut(|app| graphics::screen_point(app.world_mut(), entity, point))
}

pub fn transform_reset(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        access::moved(app, entity)?;
        app.world_mut()
            .run_system_cached_with(transform::reset, entity)
            .unwrap()
    })
}

/// Create a new image with given size and data.
pub fn image_create(
    size: Extent3d,
    data: Vec<u8>,
    texture_format: TextureFormat,
) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(image::create, (size, data, texture_format))
            .unwrap())
    })
}

/// Load an image from disk.
#[cfg(not(target_arch = "wasm32"))]
pub fn image_load(
    path: &str,
    extension: Option<&str>,
    format: Option<TextureFormat>,
) -> error::Result<Entity> {
    let input = (path.to_string(), extension.map(str::to_string), format);
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(image::load, input)
            .unwrap()
    })
}

#[cfg(target_arch = "wasm32")]
pub async fn image_load(
    path: &str,
    extension: Option<&str>,
    format: Option<TextureFormat>,
) -> error::Result<Entity> {
    let entity = image_request(path, extension, format)?;

    // poll until loaded, yielding to event loop
    while app_mut(|app| image::load_status(app.world(), entity))? == image::LoadStatus::Loading {
        // yield to let fetch complete
        wasm_bindgen_futures::JsFuture::from(js_sys::Promise::new(&mut |resolve, _| {
            web_sys::window()
                .unwrap()
                .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0)
                .unwrap();
        }))
        .await
        .unwrap();

        // run an update to process asset events
        app_mut(|app| {
            crate::graphics::pump(app);
            Ok(())
        })?;
    }
    if app_mut(|app| image::load_status(app.world(), entity))? == image::LoadStatus::Failed {
        return Err(error::ProcessingError::ImageLoadError(path.to_string()));
    }
    Ok(entity)
}

/// Start loading an image and return it at once; its size is 0 until the file is read.
/// `format` stores it in a format other than its file's.
pub fn image_request(
    path: &str,
    extension: Option<&str>,
    format: Option<TextureFormat>,
) -> error::Result<Entity> {
    let input = (path.to_string(), extension.map(str::to_string), format);
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(image::request, input)
            .unwrap()
    })
}

/// Whether a requested image has loaded, is loading or failed.
pub fn image_load_status(entity: Entity) -> error::Result<image::LoadStatus> {
    app_mut(|app| image::load_status(app.world(), entity))
}

/// Resize an existing image to new size.
/// A zero width or height keeps the image's proportions.
pub fn image_resize(entity: Entity, new_size: Extent3d) -> error::Result<()> {
    let (width, height) = image_size(entity)?;
    let new_size = image::proportional_size(width, height, new_size)?;
    app_mut(|app| {
        let limit = app
            .world()
            .resource::<bevy::render::renderer::RenderDevice>()
            .limits()
            .max_texture_dimension_2d;
        if new_size.width > limit || new_size.height > limit {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "an image cannot be resized to {} by {}: the largest side is {limit}",
                new_size.width, new_size.height
            )));
        }
        access::structural(app, entity)?;
        image::check_loaded(app.world(), entity)?;
        image::resize(app, entity, new_size)
    })
}

/// A new image with the same pixels.
pub fn image_copy(entity: Entity) -> error::Result<Entity> {
    let (width, height) = image_size(entity)?;
    image_get_region(entity, 0, 0, width, height)
}

/// Apply a filter to an image's own pixels.
pub fn image_apply_filter(entity: Entity, filter_entity: Entity) -> error::Result<()> {
    use render::filter::builtin;
    app_mut(|app| {
        image::check_loaded(app.world(), entity)?;
        render::filter::apply_to_image(app, entity, filter_entity)?;

        let registry = app.world().resource::<render::filter::FilterRegistry>();
        let is = |source: &'static str| registry.builtins.get(source) == Some(&filter_entity);
        let opaque = is(builtin::OPAQUE);
        // these leave alpha alone; any other shader may have written it
        let keeps_alpha = [
            builtin::INVERT,
            builtin::GRAY,
            builtin::THRESHOLD,
            builtin::POSTERIZE,
            builtin::ERODE,
            builtin::DILATE,
            builtin::BLUR,
        ]
        .into_iter()
        .any(is);
        let mut p_image = app
            .world_mut()
            .get_mut::<image::Image>(entity)
            .ok_or(error::ProcessingError::ImageNotFound)?;
        if opaque {
            p_image.translucent = false;
        } else if !keeps_alpha {
            p_image.translucent = true;
        }
        Ok(())
    })
}

/// The format an image stores its pixels in.
pub fn image_format(entity: Entity) -> error::Result<TextureFormat> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<image::Image>(entity)
            .ok_or(error::ProcessingError::ImageNotFound)?
            .texture_format)
    })
}

/// The format a graphics stores its canvas in.
pub fn graphics_format(entity: Entity) -> error::Result<TextureFormat> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<graphics::Graphics>(entity)
            .ok_or(error::ProcessingError::GraphicsNotFound)?
            .texture_format)
    })
}

/// Get the pixel dimensions `(width, height)` of an image.
pub fn image_size(entity: Entity) -> error::Result<(u32, u32)> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(image::dimensions, entity)
            .unwrap()
    })
}

/// Blit a source into a destination image (a sampling copy that handles differing
/// size/format). `src` is either an image or, when `src_is_graphics`, a graphics
/// render target (which is flushed first so its latest content is copied).
pub fn image_copy_from(dst: Entity, src: Entity, src_is_graphics: bool) -> error::Result<()> {
    app_mut(|app| {
        image::check_loaded(app.world(), dst)?;
        let handle = |app: &App, entity| {
            app.world()
                .get::<image::Image>(entity)
                .map(|image| image.handle.clone())
                .ok_or(error::ProcessingError::ImageNotFound)
        };
        if !src_is_graphics {
            image::check_loaded(app.world(), src)?;
            if handle(app, src)? == handle(app, dst)? {
                return Ok(());
            }
        }
        image::check_drawable(app.world(), dst)?;
        if !src_is_graphics {
            let (src_handle, dst_handle) = (handle(app, src)?, handle(app, dst)?);
            let gpu = app
                .sub_app(bevy::render::RenderApp)
                .world()
                .resource::<bevy::render::render_asset::RenderAssets<bevy::render::texture::GpuImage>>();
            let ready = gpu.get(&src_handle).is_some() && gpu.get(&dst_handle).is_some();
            let mut work_access = access::AccessSet::reading(app.world(), src);
            work_access.write(app.world(), dst);
            if access::plan(app, &work_access, ready)? == access::Plan::Ordered {
                image::sync_gpu(app, src)?;
                image::sync_gpu(app, dst)?;
                let translucent = app
                    .world()
                    .get::<image::Image>(src)
                    .is_none_or(|img| img.translucent);
                if let Some(mut dst_image) = app.world_mut().get_mut::<image::Image>(dst) {
                    dst_image.translucent = translucent;
                }
                compute_camera::queue_work(
                    app,
                    compute_camera::ComputeWork::Blit {
                        source: src_handle,
                        target: dst_handle,
                    },
                    &work_access,
                );
                return image::gpu_wrote(app, dst);
            }
        }
        if access::write(app, dst, false)? == access::Plan::Pump {
            graphics::pump(app);
        }
        let source = if src_is_graphics {
            crate::graphics::flush(app, src)?;
            image::BlitSource::Graphics(src)
        } else {
            // Ensure both images are extracted to the render world (a graphics
            // source is covered by its flush above; a bare image source is not).
            crate::graphics::pump(app);
            let handle = app
                .world()
                .get::<image::Image>(src)
                .ok_or(error::ProcessingError::ImageNotFound)?
                .handle
                .clone();
            image::BlitSource::Image(handle)
        };
        // a render target's alpha is unknown until read back, so it is assumed translucent
        let translucent = match &source {
            image::BlitSource::Graphics(_) => true,
            image::BlitSource::Image(_) => app
                .world()
                .get::<image::Image>(src)
                .is_none_or(|img| img.translucent),
        };
        let mut dst_image = app
            .world_mut()
            .get_mut::<image::Image>(dst)
            .ok_or(error::ProcessingError::ImageNotFound)?;
        dst_image.translucent = translucent;
        let dst_handle = dst_image.handle.clone();
        app.sub_app_mut(bevy::render::RenderApp)
            .world_mut()
            .run_system_cached_with(image::blit, (dst_handle, source))
            .unwrap()?;
        image::gpu_wrote(app, dst)
    })
}

/// One pixel of an image; `None` outside it, where Processing's `get` is transparent black
pub fn image_get_pixel(entity: Entity, x: i64, y: i64) -> error::Result<Option<LinearRgba>> {
    app_mut(|app| {
        if image::load_status(app.world(), entity)? != image::LoadStatus::Loaded {
            return Ok(None);
        }
        image::sync_cpu(app, entity)?;
        image::cpu_pixel(app.world(), entity, x, y)
    })
}

/// A new image holding the block at (`x`, `y`).
pub fn image_get_region(
    entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
) -> error::Result<Entity> {
    if width == 0 || height == 0 {
        return Err(error::ProcessingError::InvalidArgument(
            "a sub-image needs a width and height above zero".to_string(),
        ));
    }
    app_mut(|app| {
        image::check_loaded(app.world(), entity)?;
        image::sync_cpu(app, entity)?;
        let (data, format) = image::cpu_region(app.world(), entity, x, y, width, height)?;
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        Ok(app
            .world_mut()
            .run_system_cached_with(image::create, (size, data, format))
            .unwrap())
    })
}

/// The image's pixels; served from the CPU copy unless the GPU wrote the texture
pub fn image_readback(entity: Entity) -> error::Result<Vec<LinearRgba>> {
    app_mut(|app| {
        if image::load_status(app.world(), entity)? != image::LoadStatus::Loaded {
            return Ok(Vec::new());
        }
        image::sync_cpu(app, entity)?;
        image::cpu_pixels(app.world(), entity)
    })
}

/// Replace every pixel of an image.
pub fn image_update(entity: Entity, pixels: &[LinearRgba]) -> error::Result<()> {
    app_mut(|app| {
        image::check_loaded(app.world(), entity)?;
        let ordered = image::before_cpu_write(app, entity)?;
        let world = app.world_mut();
        let size = world
            .get::<image::Image>(entity)
            .ok_or(error::ProcessingError::ImageNotFound)?
            .size;
        image::cpu_write_region(world, entity, 0, 0, size.width, size.height, pixels)?;
        world
            .get_mut::<image::Image>(entity)
            .ok_or(error::ProcessingError::ImageNotFound)?
            .translucent = pixels.iter().any(|p| p.alpha < 1.0);
        if ordered {
            image::queue_cpu_writes(app, entity)?;
        }
        Ok(())
    })
}

/// Replace an image's contents from raw bytes already laid out in its texture
/// format.
pub fn image_update_raw(entity: Entity, data: &[u8]) -> error::Result<()> {
    app_mut(|app| {
        image::check_loaded(app.world(), entity)?;
        let ordered = image::before_cpu_write(app, entity)?;
        let world = app.world_mut();
        image::cpu_write(world, entity, data.to_vec())?;
        let mut p_image = world
            .get_mut::<image::Image>(entity)
            .ok_or(error::ProcessingError::ImageNotFound)?;
        let (size, texture_format) = (p_image.size, p_image.texture_format);
        p_image.translucent =
            image::has_translucent_pixels(data, texture_format, size.width, size.height);
        if ordered {
            image::queue_cpu_writes(app, entity)?;
        }
        Ok(())
    })
}

/// Write a block of pixels at (`x`, `y`); parts outside the image are dropped.
pub fn image_update_region(
    entity: Entity,
    x: i64,
    y: i64,
    width: u32,
    height: u32,
    pixels: &[LinearRgba],
) -> error::Result<()> {
    app_mut(|app| {
        image::check_loaded(app.world(), entity)?;
        image::sync_cpu(app, entity)?;
        let ordered = image::before_cpu_write(app, entity)?;
        let world = app.world_mut();
        image::cpu_write_region(world, entity, x, y, width, height, pixels)?;
        if pixels.iter().any(|p| p.alpha < 1.0) {
            world
                .get_mut::<image::Image>(entity)
                .ok_or(error::ProcessingError::ImageNotFound)?
                .translucent = true;
        }
        if ordered {
            image::queue_cpu_writes(app, entity)?;
        }
        Ok(())
    })
}

/// Set the sampler for an image (filter mode + wrap modes).
pub fn image_set_sampler(entity: Entity, filter: u8, wrap_x: u8, wrap_y: u8) -> error::Result<()> {
    app_mut(|app| {
        access::structural(app, entity)?;
        // the edit uploads the CPU copy again, so it must hold the current pixels
        image::sync_cpu(app, entity)?;
        app.world_mut()
            .run_system_cached_with(image::set_sampler, (entity, filter, wrap_x, wrap_y))
            .unwrap()?;
        // uploaded now, before a later write can change what goes up
        graphics::pump(app);
        Ok(())
    })
}

/// Destroy an existing image and free its resources.
pub fn image_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| destroy::request(app.world_mut(), entity, destroy::DestroyKind::Image))
}

/// A strength of 1 lights a white matte surface facing the light to white.
pub fn light_create_directional(
    graphics_entity: Entity,
    color: Color,
    strength: f32,
) -> error::Result<Entity> {
    light_create(
        graphics_entity,
        render::command::LightKind::directional(color, strength),
    )
}

pub fn light_create_point(
    graphics_entity: Entity,
    color: Color,
    strength: f32,
    falloff: light::Falloff,
    radius: f32,
) -> error::Result<Entity> {
    light_create(
        graphics_entity,
        render::command::LightKind::point(color, strength, falloff, radius),
    )
}

pub fn light_create_spot(
    graphics_entity: Entity,
    color: Color,
    strength: f32,
    falloff: light::Falloff,
    radius: f32,
    angle: f32,
    softness: f32,
) -> error::Result<Entity> {
    light_create(
        graphics_entity,
        render::command::LightKind::spot(color, strength, falloff, radius, angle, softness),
    )
}

/// Adds light from every direction to the frame; a strength of 1 shows surfaces in their own color.
pub fn graphics_ambient_light(
    graphics_entity: Entity,
    color: Color,
    strength: f32,
) -> error::Result<()> {
    graphics_record_command(
        graphics_entity,
        DrawCommand::AmbientLight { color, strength },
    )
}

/// Adds the default lighting to the frame: a gray ambient light and a light along the -z axis.
pub fn graphics_lights(graphics_entity: Entity) -> error::Result<()> {
    // an edge-on face shows mid gray and a facing one white, like Processing's `lights()`
    let ambient = Color::srgb_u8(128, 128, 128);
    let direct = 1.0 - ambient.to_linear().red;
    graphics_ambient_light(graphics_entity, ambient, 1.0)?;
    graphics_immediate_light(
        graphics_entity,
        render::command::LightKind::directional(Color::WHITE, direct),
        Transform::default().looking_to(Vec3::NEG_Z, Vec3::Y),
    )
}

fn light_create(
    graphics_entity: Entity,
    kind: render::command::LightKind,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(light::create, (graphics_entity, kind, Transform::default()))
            .unwrap()
    })
}

/// Adds a light to the frame.
pub fn graphics_light(graphics_entity: Entity, light_entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(light::check_belongs_to, (light_entity, graphics_entity))
            .unwrap()?;
        app.world_mut()
            .run_system_cached_with(
                graphics::record_command,
                (graphics_entity, DrawCommand::Light(light_entity)),
            )
            .unwrap()
    })
}

/// Adds a light to the frame.
pub fn graphics_immediate_light(
    graphics_entity: Entity,
    kind: render::command::LightKind,
    transform: Transform,
) -> error::Result<()> {
    app_mut(|app| {
        let light_entity = app
            .world_mut()
            .run_system_cached_with(light::create, (graphics_entity, kind, transform))
            .unwrap()?;
        app.world_mut()
            .entity_mut(light_entity)
            .insert(render::DrawTransient(graphics_entity));
        app.world_mut()
            .run_system_cached_with(
                graphics::record_command,
                (graphics_entity, DrawCommand::Light(light_entity)),
            )
            .unwrap()
    })
}

pub fn light_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| destroy::request(app.world_mut(), entity, destroy::DestroyKind::Light))
}

pub fn geometry_layout_create() -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::layout::create, ())
            .unwrap())
    })
}

pub fn geometry_layout_add_position(entity: Entity) -> error::Result<()> {
    app_mut(|app| geometry::layout::add_position(app.world_mut(), entity))
}

pub fn geometry_layout_add_normal(entity: Entity) -> error::Result<()> {
    app_mut(|app| geometry::layout::add_normal(app.world_mut(), entity))
}

pub fn geometry_layout_add_color(entity: Entity) -> error::Result<()> {
    app_mut(|app| geometry::layout::add_color(app.world_mut(), entity))
}

pub fn geometry_layout_add_uv(entity: Entity) -> error::Result<()> {
    app_mut(|app| geometry::layout::add_uv(app.world_mut(), entity))
}

pub fn geometry_layout_add_attribute(
    layout_entity: Entity,
    attr_entity: Entity,
) -> error::Result<()> {
    app_mut(|app| geometry::layout::add_attribute(app.world_mut(), layout_entity, attr_entity))
}

pub fn geometry_layout_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::layout::destroy, entity)
            .unwrap();
        Ok(())
    })
}

pub fn geometry_attribute_create(
    name: impl Into<String>,
    format: AttributeFormat,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::attribute::create, (name.into(), format))
            .unwrap()
    })
}

/// The attribute named `name`, if one has been created.
pub fn geometry_attribute_find(name: impl Into<String>) -> error::Result<Option<Entity>> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::attribute::find, name.into())
            .unwrap())
    })
}

pub fn geometry_attribute_position() -> Entity {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<geometry::BuiltinAttributes>()
            .position)
    })
    .unwrap()
}

pub fn geometry_attribute_normal() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().normal)).unwrap()
}

pub fn geometry_attribute_color() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().color)).unwrap()
}

pub fn geometry_attribute_uv() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().uv)).unwrap()
}

pub fn geometry_attribute_rotation() -> Entity {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<geometry::BuiltinAttributes>()
            .rotation)
    })
    .unwrap()
}

pub fn geometry_attribute_scale() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().scale)).unwrap()
}

pub fn geometry_attribute_life() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().life)).unwrap()
}

pub fn geometry_attribute_velocity() -> Entity {
    app_mut(|app| {
        Ok(app
            .world()
            .resource::<geometry::BuiltinAttributes>()
            .velocity)
    })
    .unwrap()
}

pub fn geometry_attribute_age() -> Entity {
    app_mut(|app| Ok(app.world().resource::<geometry::BuiltinAttributes>().age)).unwrap()
}

pub fn geometry_attribute_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::attribute::destroy, entity)
            .unwrap()?;
        Ok(())
    })
}

pub fn geometry_attribute_info(entity: Entity) -> error::Result<(String, AttributeFormat)> {
    app_mut(|app| {
        let attr = app
            .world()
            .get::<geometry::Attribute>(entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        Ok((attr.name.to_string(), attr.format))
    })
}

pub fn geometry_create(topology: geometry::Topology) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::create, topology)
            .unwrap())
    })
}

pub fn geometry_create_with_layout(
    layout_entity: Entity,
    topology: geometry::Topology,
) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::create_with_layout, (layout_entity, topology))
            .unwrap()
    })
}

pub fn geometry_normal(entity: Entity, normal: Vec3) -> error::Result<()> {
    app_mut(|app| geometry::normal(app.world_mut(), entity, normal))
}

pub fn geometry_color(entity: Entity, color: Color) -> error::Result<()> {
    app_mut(|app| {
        access::close_users(app, entity)?;
        access::wrote(app.world_mut(), entity);
        geometry::color(app.world_mut(), entity, color)
    })
}

pub fn geometry_uv(entity: Entity, u: f32, v: f32) -> error::Result<()> {
    app_mut(|app| geometry::uv(app.world_mut(), entity, u, v))
}

pub fn geometry_attribute(
    geo_entity: Entity,
    attr_entity: Entity,
    value: AttributeValue,
) -> error::Result<()> {
    app_mut(|app| geometry::attribute(app.world_mut(), geo_entity, attr_entity, value))
}

pub fn geometry_attribute_float(
    geo_entity: Entity,
    attr_entity: Entity,
    v: f32,
) -> error::Result<()> {
    geometry_attribute(geo_entity, attr_entity, AttributeValue::Float(v))
}

pub fn geometry_attribute_float2(
    geo_entity: Entity,
    attr_entity: Entity,
    x: f32,
    y: f32,
) -> error::Result<()> {
    geometry_attribute(geo_entity, attr_entity, AttributeValue::Float2([x, y]))
}

pub fn geometry_attribute_float3(
    geo_entity: Entity,
    attr_entity: Entity,
    x: f32,
    y: f32,
    z: f32,
) -> error::Result<()> {
    geometry_attribute(geo_entity, attr_entity, AttributeValue::Float3([x, y, z]))
}

pub fn geometry_attribute_float4(
    geo_entity: Entity,
    attr_entity: Entity,
    x: f32,
    y: f32,
    z: f32,
    w: f32,
) -> error::Result<()> {
    geometry_attribute(
        geo_entity,
        attr_entity,
        AttributeValue::Float4([x, y, z, w]),
    )
}

pub fn geometry_vertex(entity: Entity, position: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::vertex, (entity, position))
            .unwrap()
    })
}

pub fn geometry_index(entity: Entity, i: u32) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::index, (entity, i))
            .unwrap()
    })
}

pub fn geometry_vertex_count(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::vertex_count, entity)
            .unwrap()
    })
}

pub fn geometry_index_count(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::index_count, entity)
            .unwrap()
    })
}

pub fn geometry_get_positions(
    entity: Entity,
    start: usize,
    end: usize,
) -> error::Result<Vec<[f32; 3]>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::get_positions, (entity, start..end))
            .unwrap()
    })
}

pub fn geometry_get_normals(
    entity: Entity,
    start: usize,
    end: usize,
) -> error::Result<Vec<[f32; 3]>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::get_normals, (entity, start..end))
            .unwrap()
    })
}

pub fn geometry_get_colors(
    entity: Entity,
    start: usize,
    end: usize,
) -> error::Result<Vec<[f32; 4]>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::get_colors, (entity, start..end))
            .unwrap()
    })
}

pub fn geometry_get_uvs(entity: Entity, start: usize, end: usize) -> error::Result<Vec<[f32; 2]>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::get_uvs, (entity, start..end))
            .unwrap()
    })
}

pub fn geometry_get_indices(entity: Entity, start: usize, end: usize) -> error::Result<Vec<u32>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::get_indices, (entity, start..end))
            .unwrap()
    })
}

pub fn geometry_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| destroy::request(app.world_mut(), entity, destroy::DestroyKind::Geometry))
}

pub fn geometry_set_vertex(entity: Entity, index: u32, position: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::set_vertex, (entity, index, position))
            .unwrap()
    })
}

/// The size a geometry is scaled from.
pub fn geometry_size(entity: Entity) -> error::Result<Vec2> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(geometry::size, entity)
            .unwrap()
    })
}

/// Draws a geometry moved to `position`, scaled to `size` if one is given.
pub fn graphics_draw_geometry_at(
    graphics_entity: Entity,
    geometry: Entity,
    position: Vec2,
    size: Option<Vec2>,
) -> error::Result<()> {
    let scale = match size {
        Some(size) => {
            let extent = geometry_size(geometry)?;
            if extent.x > 0.0 && extent.y > 0.0 {
                size / extent
            } else {
                Vec2::ONE
            }
        }
        None => Vec2::ONE,
    };
    let commands = [
        DrawCommand::PushMatrix,
        DrawCommand::Translate(position.extend(0.0)),
        DrawCommand::Scale(scale.extend(1.0)),
        DrawCommand::Geometry(geometry),
        DrawCommand::PopMatrix,
    ];
    for command in commands {
        graphics_record_command(graphics_entity, command)?;
    }
    Ok(())
}

/// Makes every vertex white, so the fill alone colors the geometry.
pub fn geometry_clear_colors(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        access::structural(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::clear_colors, entity)
            .unwrap()
    })
}

/// Sets a triangle geometry's normals from its faces.
pub fn geometry_compute_normals(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::compute_normals, entity)
            .unwrap()
    })
}

pub fn geometry_set_normal(entity: Entity, index: u32, normal: Vec3) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::set_normal, (entity, index, normal))
            .unwrap()
    })
}

pub fn geometry_set_color(entity: Entity, index: u32, color: Vec4) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::set_color, (entity, index, color))
            .unwrap()?;
        if color.w < 1.0
            && let Some(mut geometry) = app.world_mut().get_mut::<geometry::Geometry>(entity)
        {
            geometry.translucent = true;
        }
        Ok(())
    })
}

pub fn geometry_set_uv(entity: Entity, index: u32, uv: Vec2) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, entity)?;
        app.world_mut()
            .run_system_cached_with(geometry::set_uv, (entity, index, uv))
            .unwrap()
    })
}

pub fn geometry_get_attribute(
    geo_entity: Entity,
    attr_entity: Entity,
    index: u32,
) -> error::Result<AttributeValue> {
    app_mut(|app| {
        let attr = app
            .world()
            .get::<geometry::Attribute>(attr_entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        let inner = attr.inner;
        app.world_mut()
            .run_system_cached_with(geometry::get_attribute, (geo_entity, inner, index))
            .unwrap()
    })
}

pub fn geometry_get_attributes(
    geo_entity: Entity,
    attr_entity: Entity,
    start: usize,
    end: usize,
) -> error::Result<Vec<AttributeValue>> {
    app_mut(|app| {
        let attr = app
            .world()
            .get::<geometry::Attribute>(attr_entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        let inner = attr.inner;
        app.world_mut()
            .run_system_cached_with(geometry::get_attributes, (geo_entity, inner, start..end))
            .unwrap()
    })
}

pub fn geometry_set_attribute(
    geo_entity: Entity,
    attr_entity: Entity,
    index: u32,
    value: AttributeValue,
) -> error::Result<()> {
    app_mut(|app| {
        access::edit_mesh(app, geo_entity)?;
        let attr = app
            .world()
            .get::<geometry::Attribute>(attr_entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        let inner = attr.inner;
        app.world_mut()
            .run_system_cached_with(geometry::set_attribute, (geo_entity, inner, index, value))
            .unwrap()
    })
}

pub fn geometry_create_from_mesh(mesh: Mesh) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::create_from_mesh, mesh)
            .unwrap())
    })
}

pub fn geometry_box(width: f32, height: f32, depth: f32) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::create_box, (width, height, depth))
            .unwrap())
    })
}

pub fn geometry_sphere(radius: f32, sectors: u32, stacks: u32) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::create_sphere, (radius, sectors, stacks))
            .unwrap())
    })
}

/// 3d lattice of `nx * ny * nz` `PointList` vertices centered at the origin,
/// `spacing` units apart. Intended as a position source for
/// [`particles_create_from_geometry`].
pub fn geometry_grid(nx: u32, ny: u32, nz: u32, spacing: f32) -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(geometry::create_grid, (nx, ny, nz, spacing))
            .unwrap())
    })
}

pub fn shader_create(source: &str) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(material::custom::create_shader, source.to_string())
            .unwrap()
    })
}

pub fn shader_create_with_features(
    source: &str,
    features: &[(&str, bool)],
) -> error::Result<Entity> {
    let features: Vec<(String, bool)> = features.iter().map(|(k, v)| (k.to_string(), *v)).collect();
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(
                material::custom::create_shader_with_features,
                (source.to_string(), features),
            )
            .unwrap()
    })
}

/// load a shader. Accepts either an asset-relative path (`"shaders/foo.wgsl"`)
/// or a URL-scheme asset path (`"embedded://crate/file.wgsl"`).
pub fn shader_load(path: &str) -> error::Result<Entity> {
    let path = path.to_string();
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(material::custom::load_shader, path)
            .unwrap()
    })
}

pub fn shader_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        let filter = app
            .world_mut()
            .resource_mut::<render::filter::FilterRegistry>()
            .by_shader
            .remove(&entity);
        let compute = app
            .world_mut()
            .resource_mut::<compute::ComputeRegistry>()
            .by_shader
            .remove(&entity);
        for made in filter.into_iter().chain(compute) {
            if let Ok(made) = app.world_mut().get_entity_mut(made) {
                made.despawn();
            }
        }
        app.world_mut()
            .run_system_cached_with(material::custom::destroy_shader, entity)
            .unwrap()
    })
}

pub fn material_create_custom(shader: Entity) -> error::Result<Entity> {
    app_mut(|app| {
        let material = app
            .world_mut()
            .run_system_cached_with(material::custom::create_custom, shader)
            .unwrap()?;
        app.world_mut()
            .entity_mut(material)
            .insert(access::MaterialShader(shader));
        Ok(material)
    })
}

pub fn material_create_pbr() -> error::Result<Entity> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached(material::create_pbr)
            .unwrap())
    })
}

/// `material_create_pbr` with `unlit = true` set on the base StandardMaterial.
pub fn material_create_unlit() -> error::Result<Entity> {
    let entity = material_create_pbr()?;
    material_set_unlit(entity, true)?;
    Ok(entity)
}

/// set the albedo source to a constant srgba color. If the material is
/// currently buffer-backed, swaps the asset back to plain PBR while
/// preserving every other `StandardMaterial` field.
// NOTE: constant albedo/emissive are plain PBR uniforms — set them via
// `material_set(entity, "color" | "emissive", Float4(..))`. Only the
// per-particle *buffer* variants are special (see material_set_*_buffer below).

#[derive(Copy, Clone)]
enum ParticlesBufferSlot {
    Albedo,
    Emissive,
}

fn material_set_particles_buffer(
    entity: Entity,
    buffer_entity: Entity,
    slot: ParticlesBufferSlot,
) -> error::Result<()> {
    use crate::material::ProcessingMaterial;
    use crate::particles::material::{ParticlesExtension, ParticlesMaterial};
    use crate::render::material::MaterialHandle;
    use bevy::pbr::ExtendedMaterial;

    type DefaultMat = ExtendedMaterial<StandardMaterial, ProcessingMaterial>;

    app_mut(|app| {
        access::edit_material(app, entity)?;
        let buffer = app
            .world()
            .get::<compute::Buffer>(buffer_entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        if let Some(layout) = buffer.layout
            && layout.components() != 4
        {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "particle colors are `vec4<f32>`, but the buffer holds {}-component elements",
                layout.components()
            )));
        }
        let buffer_handle = buffer.handle.clone();
        let untyped = app
            .world()
            .get::<MaterialHandle>(entity)
            .ok_or(error::ProcessingError::MaterialNotFound)?
            .0
            .clone();

        if let Ok(handle) = untyped.clone().try_typed::<ParticlesMaterial>() {
            let mut mats = app.world_mut().resource_mut::<Assets<ParticlesMaterial>>();
            let mat = mats
                .get_mut(&handle)
                .ok_or(error::ProcessingError::MaterialNotFound)?;
            let ext = &mut mat.into_inner().extension;
            match slot {
                ParticlesBufferSlot::Albedo => ext.colors = Some(buffer_handle),
                ParticlesBufferSlot::Emissive => ext.emissive_colors = Some(buffer_handle),
            }
            access::dependencies_changed(app.world_mut());
            return Ok(());
        }

        let Ok(handle) = untyped.try_typed::<DefaultMat>() else {
            return Err(error::ProcessingError::MaterialNotFound);
        };
        let world = app.world_mut();
        let preserved = {
            let mut mats = world.resource_mut::<Assets<DefaultMat>>();
            let base = mats
                .get(&handle)
                .ok_or(error::ProcessingError::MaterialNotFound)?
                .base
                .clone();
            mats.remove(&handle);
            base
        };
        let extension = match slot {
            ParticlesBufferSlot::Albedo => ParticlesExtension {
                colors: Some(buffer_handle),
                emissive_colors: None,
            },
            ParticlesBufferSlot::Emissive => ParticlesExtension {
                colors: None,
                emissive_colors: Some(buffer_handle),
            },
        };
        let new_handle = world
            .resource_mut::<Assets<ParticlesMaterial>>()
            .add(ExtendedMaterial {
                base: preserved,
                extension,
            });
        world
            .entity_mut(entity)
            .insert(MaterialHandle(new_handle.untyped()));
        access::dependencies_changed(world);
        Ok(())
    })
}

pub fn material_set_albedo_buffer(
    entity: Entity,
    color_buffer_entity: Entity,
) -> error::Result<()> {
    material_set_particles_buffer(entity, color_buffer_entity, ParticlesBufferSlot::Albedo)
}

pub fn material_set_emissive_buffer(
    entity: Entity,
    emissive_buffer_entity: Entity,
) -> error::Result<()> {
    material_set_particles_buffer(
        entity,
        emissive_buffer_entity,
        ParticlesBufferSlot::Emissive,
    )
}

pub fn material_set(
    entity: Entity,
    name: impl Into<String>,
    value: shader_value::ShaderValue,
) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        let name = name.into();
        app.world_mut()
            .run_system_cached_with(material::set_property, (entity, name, value))
            .unwrap()?;
        access::dependencies_changed(app.world_mut());
        Ok(())
    })
}

/// Discards a material's fragments with alpha below `cutoff`; `None` keeps them all.
pub fn material_set_mask(entity: Entity, cutoff: Option<f32>) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_mask, (entity, cutoff))
            .unwrap()
    })
}

pub fn material_set_double_sided(entity: Entity, value: bool) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_double_sided, (entity, value))
            .unwrap()
    })
}

pub fn material_set_unlit(entity: Entity, value: bool) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_unlit, (entity, value))
            .unwrap()
    })
}

pub fn material_set_depth_write(entity: Entity, value: bool) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_depth_write, (entity, value))
            .unwrap()
    })
}

pub fn material_set_depth_test(entity: Entity, value: bool) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_depth_test, (entity, value))
            .unwrap()
    })
}

/// How a material combines with what is behind it; `None` follows the current blend mode.
pub fn material_set_blend_mode(
    entity: Entity,
    blend: Option<render::command::Blend>,
) -> error::Result<()> {
    app_mut(|app| {
        access::edit_material(app, entity)?;
        app.world_mut()
            .run_system_cached_with(material::set_blend_mode, (entity, blend))
            .unwrap()
    })
}

pub fn material_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| destroy::request(app.world_mut(), entity, destroy::DestroyKind::Material))
}

pub fn surface_focused(entity: Entity) -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::focused, entity)
            .unwrap())
    })
}

pub fn surface_transparent(entity: Entity) -> error::Result<bool> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::transparent, entity)
            .unwrap())
    })
}

pub fn surface_scale_factor(entity: Entity) -> error::Result<f32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::scale_factor, entity)
            .unwrap())
    })
}

pub fn surface_physical_width(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::physical_width, entity)
            .unwrap())
    })
}

pub fn surface_physical_height(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::physical_height, entity)
            .unwrap())
    })
}

pub fn surface_width(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::width, entity)
            .unwrap())
    })
}

pub fn surface_height(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::height, entity)
            .unwrap())
    })
}

pub fn monitor_list() -> error::Result<Vec<Entity>> {
    app_mut(|app| Ok(app.world_mut().run_system_cached(monitor::list).unwrap()))
}

pub fn monitor_primary() -> error::Result<Option<Entity>> {
    app_mut(|app| Ok(app.world_mut().run_system_cached(monitor::primary).unwrap()))
}

pub fn monitor_width(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(monitor::width, entity)
            .unwrap())
    })
}

pub fn monitor_height(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(monitor::height, entity)
            .unwrap())
    })
}

pub fn monitor_scale_factor(entity: Entity) -> error::Result<f64> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(monitor::scale_factor, entity)
            .unwrap())
    })
}

pub fn monitor_refresh_rate_millihertz(entity: Entity) -> error::Result<Option<u32>> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(monitor::refresh_rate_millihertz, entity)
            .unwrap())
    })
}

pub fn monitor_name(entity: Entity) -> error::Result<Option<String>> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(monitor::name, entity)
            .unwrap())
    })
}

pub fn monitor_position(entity: Entity) -> error::Result<bevy::math::IVec2> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::monitor_position, entity)
            .unwrap())
    })
}

pub fn monitor_workarea(entity: Entity) -> error::Result<bevy::math::IRect> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(surface::monitor_workarea, entity)
            .unwrap())
    })
}

pub fn frame_count() -> error::Result<u32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached(time::frame_count)
            .unwrap())
    })
}

pub fn set_frame_count(n: u32) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(time::set_frame_count, n)
            .unwrap();
        Ok(())
    })
}

pub fn frame_timing() -> error::Result<time::FrameTiming> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached(time::frame_timing)
            .unwrap())
    })
}

pub fn set_frame_timing(timing: time::FrameTiming) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(time::set_frame_timing, timing)
            .unwrap();
        Ok(())
    })
}

pub fn advance_frame_count() -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached(time::advance_frame_count)
            .unwrap();
        Ok(())
    })
}

pub fn frame_rate() -> error::Result<f32> {
    app_mut(|app| Ok(app.world_mut().run_system_cached(time::frame_rate).unwrap()))
}

/// Steps sketch time by `step` per frame instead of following the wall clock.
pub fn clock_lock(step: std::time::Duration) -> error::Result<time::ClockLock> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached_with(time::lock_clock, step)
            .unwrap())
    })
}

/// Moves a stepped clock to `frame` steps from where it started, if it is not there yet.
pub fn clock_step(frame: u64) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(time::step_clock, frame)
            .unwrap();
        Ok(())
    })
}

/// Lets go of the stepped clock; time follows the wall clock once nothing holds it.
pub fn clock_unlock() -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached(time::unlock_clock)
            .unwrap();
        Ok(())
    })
}

pub fn delta_time() -> error::Result<f32> {
    app_mut(|app| Ok(app.world_mut().run_system_cached(time::delta_secs).unwrap()))
}

pub fn elapsed_time() -> error::Result<f32> {
    app_mut(|app| {
        Ok(app
            .world_mut()
            .run_system_cached(time::elapsed_secs)
            .unwrap())
    })
}

/// Reads an OBJ or STL file or URL as a geometry; an OBJ's material file colors its vertices.
#[cfg(not(target_arch = "wasm32"))]
pub fn model_load(path: &str) -> error::Result<Entity> {
    let failed = |e: &dyn std::fmt::Display| error::ProcessingError::ModelLoadError(e.to_string());
    let locate = |path: &str| {
        app_mut(|app| {
            let world = app.world();
            Ok((
                world.resource::<AssetServer>().clone(),
                asset::asset_path(world.resource::<processing_core::config::Config>(), path),
            ))
        })
    };
    let read = |path: &str| {
        let (server, path) = locate(path)?;
        bevy::tasks::block_on(svg::read(server, path)).map_err(|e| failed(&e))
    };
    let name = path.split(['?', '#']).next().unwrap_or(path);
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    let data = read(path)?;
    let mesh = match extension.as_deref() {
        Some("obj") => {
            // a material file is named relative to the model
            let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
            model::obj_mesh(&data, |file| {
                let sibling = match folder {
                    "" => file.to_string(),
                    folder => format!("{folder}/{file}"),
                };
                read(&sibling).ok()
            })?
        }
        Some("stl") => model::stl_mesh(&data)?,
        _ => {
            return Err(failed(&format!("{path}: a model is an .obj or .stl file")));
        }
    };
    let translucent = match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) => {
            colors.iter().any(|color| color[3] < 1.0)
        }
        _ => false,
    };
    let geometry = geometry_create_from_mesh(mesh)?;
    app_mut(|app| {
        if let Some(mut geometry) = app.world_mut().get_mut::<geometry::Geometry>(geometry) {
            geometry.translucent = translucent;
        }
        Ok(geometry)
    })
}

/// Parses an SVG document.
pub fn svg_create(data: &[u8]) -> error::Result<Entity> {
    let svg = svg::parse(data)?;
    app_mut(|app| Ok(app.world_mut().spawn(svg).id()))
}

/// Reads and parses the SVG file or URL at `path`.
#[cfg(not(target_arch = "wasm32"))]
pub fn svg_load(path: &str) -> error::Result<Entity> {
    let (server, path) = app_mut(|app| {
        let world = app.world();
        Ok((
            world.resource::<AssetServer>().clone(),
            asset::asset_path(world.resource::<processing_core::config::Config>(), path),
        ))
    })?;
    let data = bevy::tasks::block_on(svg::read(server, path))?;
    svg_create(&data)
}

/// The document's width and height.
pub fn svg_size(entity: Entity) -> error::Result<(f32, f32)> {
    app_mut(|app| {
        let svg = app
            .world()
            .get::<svg::Svg>(entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        Ok((svg.width, svg.height))
    })
}

/// The ids of the document's elements, in order.
pub fn svg_names(entity: Entity) -> error::Result<Vec<String>> {
    app_mut(|app| {
        let svg = app
            .world()
            .get::<svg::Svg>(entity)
            .ok_or(error::ProcessingError::InvalidEntity)?;
        Ok(svg.names())
    })
}

/// A geometry of the whole document, or of the element with id `name`.
pub fn svg_geometry(entity: Entity, name: Option<&str>) -> error::Result<Entity> {
    let meshes = app_mut(|app| {
        app.world()
            .get::<svg::Svg>(entity)
            .ok_or(error::ProcessingError::InvalidEntity)?
            .meshes(name)
    })?;
    let translucent = |mesh: &Mesh| match mesh.attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) => {
            colors.iter().any(|color| color[3] < 1.0)
        }
        _ => false,
    };
    let fill_translucent = translucent(&meshes.fill);
    let stroke_translucent = translucent(&meshes.stroke);
    let stroked = meshes.stroke.count_vertices() > 0;
    let page = Vec2::from(svg_size(entity)?);
    let geometry = geometry_create_from_mesh(meshes.fill)?;
    app_mut(|app| {
        let strokes = stroked.then(|| geometry::StrokeMesh {
            mesh: app
                .world_mut()
                .resource_mut::<Assets<Mesh>>()
                .add(meshes.stroke),
            translucent: stroke_translucent,
            colored: true,
        });
        if let Some(mut geometry) = app.world_mut().get_mut::<geometry::Geometry>(geometry) {
            geometry.translucent = fill_translucent;
            geometry.edges = geometry::Edges::None;
            geometry.size = Some(page);
            geometry.strokes = strokes;
            geometry.layers = meshes.layers.max(1);
            geometry.unpainted = Some(Box::new((meshes.unpainted_fill, meshes.unpainted_stroke)));
        }
        Ok(geometry)
    })
}

pub fn svg_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        let world = app.world_mut();
        if world.get::<svg::Svg>(entity).is_none() {
            return Err(error::ProcessingError::InvalidEntity);
        }
        world.despawn(entity);
        Ok(())
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_load(graphics_entity: Entity, path: &str) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::load, (graphics_entity, path.to_string()))
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_geometry(gltf_entity: Entity, name: &str) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::geometry, (gltf_entity, name.to_string()))
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_material(gltf_entity: Entity, name: &str) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::material, (gltf_entity, name.to_string()))
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_texture(gltf_entity: Entity, name: &str) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::texture, (gltf_entity, name.to_string()))
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_mesh_names(gltf_entity: Entity) -> error::Result<Vec<String>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::mesh_names, gltf_entity)
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_material_names(gltf_entity: Entity) -> error::Result<Vec<String>> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::material_names, gltf_entity)
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_camera(gltf_entity: Entity, index: usize) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::camera, (gltf_entity, index))
            .unwrap()
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn gltf_light(gltf_entity: Entity, index: usize) -> error::Result<Entity> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(gltf::light, (gltf_entity, index))
            .unwrap()
    })
}

pub fn buffer_create(size: u64) -> error::Result<Entity> {
    buffer_create_stored(size, None)
}

/// A zeroed buffer of `count` elements.
pub fn buffer_create_elements(layout: compute::ElementLayout, count: u64) -> error::Result<Entity> {
    buffer_create_stored(count * layout.stride as u64, Some(layout))
}

/// A zeroed buffer of `count` scalars or vectors of `components` floats or integers.
pub fn buffer_create_vectors(components: u32, count: u64) -> error::Result<Entity> {
    if !(1..=4).contains(&components) {
        return Err(error::ProcessingError::InvalidArgument(format!(
            "buffer elements have 1 to 4 components, got {components}"
        )));
    }
    buffer_create_elements(compute::ElementLayout::of(components), count)
}

fn buffer_create_stored(
    size: u64,
    layout: Option<compute::ElementLayout>,
) -> error::Result<Entity> {
    app_mut(|app| {
        let entity = app
            .world_mut()
            .run_system_cached_with(compute::create_buffer, (size, layout))
            .unwrap();
        crate::graphics::pump(app);
        Ok(entity)
    })
}

pub fn buffer_create_with_usage(
    size: u64,
    extra_usage: bevy::render::render_resource::BufferUsages,
) -> error::Result<Entity> {
    app_mut(|app| {
        let entity = app
            .world_mut()
            .run_system_cached_with(compute::create_buffer_with_usage, (size, extra_usage))
            .unwrap();
        crate::graphics::pump(app);
        Ok(entity)
    })
}

pub fn buffer_create_with_data(data: Vec<u8>) -> error::Result<Entity> {
    buffer_create_with_stored(data, None)
}

/// A buffer holding the tightly packed elements in `data`.
pub fn buffer_create_with_elements(
    layout: compute::ElementLayout,
    data: Vec<u8>,
) -> error::Result<Entity> {
    if !(data.len() as u64).is_multiple_of(layout.size as u64) {
        return Err(error::ProcessingError::InvalidArgument(format!(
            "{} bytes is not a whole number of {}-byte elements",
            data.len(),
            layout.size
        )));
    }
    buffer_create_with_stored(layout.pad(&data), Some(layout))
}

fn buffer_create_with_stored(
    data: Vec<u8>,
    layout: Option<compute::ElementLayout>,
) -> error::Result<Entity> {
    app_mut(|app| {
        let entity = app
            .world_mut()
            .run_system_cached_with(compute::create_buffer_with_data, (data, layout))
            .unwrap();
        crate::graphics::pump(app);
        Ok(entity)
    })
}

/// Bytes of data in the buffer, without element spacing.
pub fn buffer_size(entity: Entity) -> error::Result<u64> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?
            .data_size())
    })
}

pub fn buffer_layout(entity: Entity) -> error::Result<Option<compute::ElementLayout>> {
    app_mut(|app| {
        Ok(app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?
            .layout)
    })
}

/// Gives a buffer of raw bytes an element layout; its bytes become stored elements.
pub fn buffer_set_layout(entity: Entity, layout: compute::ElementLayout) -> error::Result<()> {
    app_mut(|app| {
        let mut buffer = app
            .world_mut()
            .get_mut::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        match buffer.layout {
            Some(existing) if existing == layout => Ok(()),
            Some(existing) => Err(error::ProcessingError::InvalidArgument(format!(
                "the buffer holds {}-byte elements, not {}-byte ones",
                existing.size, layout.size
            ))),
            None if !buffer.data_size().is_multiple_of(layout.stride as u64) => {
                Err(error::ProcessingError::InvalidArgument(format!(
                    "a {}-byte buffer can't hold these elements, which take {} bytes each",
                    buffer.data_size(),
                    layout.stride
                )))
            }
            None => {
                buffer.layout = Some(layout);
                Ok(())
            }
        }
    })
}

pub fn buffer_write(entity: Entity, data: Vec<u8>) -> error::Result<()> {
    buffer_write_range(entity, 0, data, true)
}

/// Writes a buffer's whole contents as elements, giving a buffer of raw bytes their layout.
/// Nothing changes on an error.
pub fn buffer_write_elements(
    entity: Entity,
    layout: compute::ElementLayout,
    data: Vec<u8>,
) -> error::Result<()> {
    let stored = app_mut(|app| {
        let buffer = app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        Ok(match buffer.layout {
            Some(_) => buffer.size,
            None => buffer.data_size(),
        })
    })?;
    let (holds, written) = (
        stored / layout.stride as u64,
        data.len() as u64 / layout.size as u64,
    );
    if stored.is_multiple_of(layout.stride as u64) && holds != written {
        return Err(error::ProcessingError::InvalidArgument(format!(
            "{written} elements were written to a buffer that holds {holds}: \
             its {stored} bytes store them {} bytes apart",
            layout.stride
        )));
    }
    buffer_set_layout(entity, layout)?;
    buffer_write(entity, data)
}

pub fn buffer_write_element(entity: Entity, offset: u64, data: Vec<u8>) -> error::Result<()> {
    buffer_write_range(entity, offset, data, false)
}

fn ensure_buffer_synced(app: &mut App, entity: Entity) -> error::Result<()> {
    let synced = |world: &World| {
        world
            .get::<compute::Buffer>(entity)
            .is_some_and(|buffer| buffer.synced)
    };
    if access::read(app, entity, synced)? {
        graphics::pump(app);
    }
    let (handle, readback_buffer, size, synced) = {
        let buf = app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        (
            buf.handle.clone(),
            buf.readback_buffer.clone(),
            buf.size,
            buf.synced,
        )
    };
    if synced {
        return Ok(());
    }
    let bytes = app
        .sub_app_mut(bevy::render::RenderApp)
        .world_mut()
        .run_system_cached_with(
            compute::read_buffer_gpu,
            (handle.clone(), readback_buffer, size),
        )
        .unwrap()?;

    let world = app.world_mut();
    {
        let mut buffers = world.resource_mut::<Assets<bevy::render::storage::ShaderBuffer>>();
        let asset = buffers
            .get_mut_untracked(handle.id())
            .ok_or(error::ProcessingError::BufferNotFound)?;
        let buffer_size = bytes.len() as u64;
        asset.data = bevy::render::storage::ShaderBufferData::Initialized {
            data: bytes.into(),
            buffer_size,
        };
    }

    let mut buf = world
        .get_mut::<compute::Buffer>(entity)
        .ok_or(error::ProcessingError::BufferNotFound)?;
    buf.synced = true;
    Ok(())
}

fn buffer_write_range(
    entity: Entity,
    offset: u64,
    data: Vec<u8>,
    exact_size: bool,
) -> error::Result<()> {
    app_mut(|app| {
        let buf = app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        let (handle, size, layout) = (buf.handle.clone(), buf.data_size(), buf.layout);
        let end = offset.checked_add(data.len() as u64).ok_or_else(|| {
            error::ProcessingError::InvalidArgument("offset + len overflow".to_string())
        })?;
        if exact_size && (offset != 0 || end != size) {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "buffer_write data length {} does not match buffer size {size}; \
                 destroy and re-create to resize, or use buffer_write_element for partial writes",
                data.len()
            )));
        }
        if end > size {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "buffer write out of bounds: offset {offset} + len {} > size {size}",
                data.len()
            )));
        }
        let (offset, _) = buf.stored_range(offset, data.len() as u64)?;
        let data = match layout {
            Some(layout) => layout.pad(&data),
            None => data,
        };
        let (offset, data) = whole_words(app, entity, offset, data)?;
        compute::write(
            app,
            entity,
            compute::BufferWrite {
                handle,
                offset,
                data,
            },
        )
    })
}

/// Widens a write to the whole words the GPU copies in, keeping the bytes around it.
fn whole_words(
    app: &mut App,
    entity: Entity,
    offset: u64,
    data: Vec<u8>,
) -> error::Result<(u64, Vec<u8>)> {
    let end = offset + data.len() as u64;
    let (start, stop) = (
        offset - offset % bevy::render::render_resource::COPY_BUFFER_ALIGNMENT,
        compute::word_aligned(end),
    );
    if (start, stop) == (offset, end) {
        return Ok((offset, data));
    }
    ensure_buffer_synced(app, entity)?;
    let handle = app
        .world()
        .get::<compute::Buffer>(entity)
        .ok_or(error::ProcessingError::BufferNotFound)?
        .handle
        .clone();
    let mut words = app
        .world()
        .resource::<Assets<bevy::render::storage::ShaderBuffer>>()
        .get(&handle)
        .and_then(compute::shader_buffer_bytes)
        .ok_or(error::ProcessingError::BufferNotFound)?[start as usize..stop as usize]
        .to_vec();
    let at = (offset - start) as usize;
    words[at..at + data.len()].copy_from_slice(&data);
    Ok((start, words))
}

pub fn buffer_read_element(entity: Entity, offset: u64, len: u64) -> error::Result<Vec<u8>> {
    buffer_read_range(entity, offset, len)
}

pub fn buffer_read(entity: Entity) -> error::Result<Vec<u8>> {
    let size = buffer_size(entity)?;
    buffer_read_range(entity, 0, size)
}

fn buffer_read_range(entity: Entity, offset: u64, len: u64) -> error::Result<Vec<u8>> {
    app_mut(|app| {
        let buf = app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        let (size, layout) = (buf.data_size(), buf.layout);
        let end = offset.checked_add(len).ok_or_else(|| {
            error::ProcessingError::InvalidArgument("offset + len overflow".to_string())
        })?;
        if end > size {
            return Err(error::ProcessingError::InvalidArgument(format!(
                "buffer read out of bounds: offset {offset} + len {len} > size {size}"
            )));
        }
        let (offset, len) = buf.stored_range(offset, len)?;
        ensure_buffer_synced(app, entity)?;
        let handle = app
            .world()
            .get::<compute::Buffer>(entity)
            .ok_or(error::ProcessingError::BufferNotFound)?
            .handle
            .clone();
        let buffers = app
            .world()
            .resource::<Assets<bevy::render::storage::ShaderBuffer>>();
        let data = buffers
            .get(&handle)
            .and_then(compute::shader_buffer_bytes)
            .ok_or(error::ProcessingError::BufferNotFound)?;
        let stored = &data[offset as usize..(offset + len) as usize];
        Ok(match layout {
            Some(layout) => layout.unpad(stored),
            None => stored.to_vec(),
        })
    })
}

pub fn buffer_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| destroy::request(app.world_mut(), entity, destroy::DestroyKind::Buffer))
}

pub fn compute_create(shader_entity: Entity) -> error::Result<Entity> {
    app_mut(|app| compute::create_compute(app, shader_entity))
}

pub fn shader_set(
    entity: Entity,
    name: impl Into<String>,
    value: shader_value::ShaderValue,
) -> error::Result<()> {
    let name = name.into();
    app_mut(|app| {
        if app
            .world()
            .get::<render::material::MaterialHandle>(entity)
            .is_some()
        {
            access::edit_material(app, entity)?;
        }
        let property = (entity, name, value);
        let handled = app
            .world_mut()
            .run_system_cached_with(shader_property::set_property, &property)
            .unwrap()?;
        if !handled {
            app.world_mut()
                .run_system_cached_with(material::set_property, property)
                .unwrap()?;
        }
        access::wrote(app.world_mut(), entity);
        access::dependencies_changed(app.world_mut());
        Ok(())
    })
}

/// The stages a shader has an entry point for: `material::custom::STAGE_*` bits.
pub fn shader_stages(entity: Entity) -> error::Result<u32> {
    app_mut(|app| {
        app.world()
            .get::<material::custom::Shader>(entity)
            .map(material::custom::Shader::stages)
            .ok_or(error::ProcessingError::ShaderNotFound)
    })
}

/// The compute kept for a shader used where a compute is expected, made on first use.
pub fn compute_for_shader(shader: Entity) -> error::Result<Entity> {
    app_mut(|app| compute::for_shader(app, shader))
}

/// Runs a compute over `x` by `y` by `z` invocations, rounded up to whole workgroups.
pub fn compute_run(compute: Entity, x: u32, y: u32, z: u32) -> error::Result<()> {
    let workgroups = app_mut(|app| {
        let size = app
            .world()
            .get::<compute::Compute>(compute)
            .ok_or(error::ProcessingError::ComputeNotFound)?
            .workgroup_size;
        let limit = app
            .world()
            .resource::<bevy::render::renderer::RenderDevice>()
            .limits()
            .max_compute_workgroups_per_dimension;
        compute::workgroups([x, y, z], size, limit)
    })?;
    match workgroups {
        Some([x, y, z]) => compute_dispatch(compute, x, y, z),
        None => Ok(()),
    }
}

pub fn compute_set(
    entity: Entity,
    name: impl Into<String>,
    value: shader_value::ShaderValue,
) -> error::Result<()> {
    shader_set(entity, name, value)
}

/// Makes a compute's current parameter values the ones `compute_reset` restores.
pub fn compute_keep_defaults(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(compute::keep_defaults, entity)
            .unwrap()
    })
}

/// Restores the parameter values kept by `compute_keep_defaults`.
pub fn compute_reset(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(compute::reset, entity)
            .unwrap()
    })
}

pub fn compute_dispatch(entity: Entity, x: u32, y: u32, z: u32) -> error::Result<()> {
    app_mut(|app| {
        let (plan, set) = access::dispatch(app, entity)?;
        if plan == access::Plan::Pump {
            graphics::pump(app);
        }
        let kernel = kernel_dispatch(app, entity, [x, y, z])?;
        let ready = |app: &mut App| {
            app.sub_app_mut(bevy::render::RenderApp)
                .world_mut()
                .run_system_cached_with(compute::check, &kernel)
                .unwrap()
        };
        let mut queued = plan == access::Plan::Ordered;
        match ready(app) {
            Err(
                error::ProcessingError::PipelineNotReady(_)
                | error::ProcessingError::ResourceNotReady(_),
            ) => {
                graphics::pump(app);
                queued = false;
                ready(app)?;
            }
            result => result?,
        }
        if queued {
            compute_camera::queue_kernel(app, kernel, &set);
            Ok(())
        } else {
            dispatch_now(app, kernel, &set)
        }
    })
}

fn dispatch_now(
    app: &mut App,
    kernel: compute::KernelDispatch,
    set: &access::AccessSet,
) -> error::Result<()> {
    image::flush_uploads(app)?;
    compute::upload_pending(app, None);
    app.sub_app_mut(bevy::render::RenderApp)
        .world_mut()
        .run_system_cached_with(compute::dispatch, kernel)
        .unwrap()?;
    app.world_mut()
        .run_system_cached_with(compute::invalidate, set.written().collect())
        .unwrap();
    Ok(())
}

pub(crate) fn compute_dispatch_no_update(
    entity: Entity,
    x: u32,
    y: u32,
    z: u32,
) -> error::Result<()> {
    compute_dispatch(entity, x, y, z)
}

fn kernel_dispatch(
    app: &App,
    entity: Entity,
    workgroups: [u32; 3],
) -> error::Result<compute::KernelDispatch> {
    let world = app.world();
    let c = world
        .get::<compute::Compute>(entity)
        .ok_or(error::ProcessingError::ComputeNotFound)?;
    Ok(compute::KernelDispatch {
        pipeline: c.pipeline_id,
        layouts: c.bind_group_layout_descriptors.clone(),
        shader: c.shader.clone(),
        mesh_bindings: compute::resolve_mesh_bindings(world, c)?,
        workgroups,
    })
}

pub fn compute_destroy(entity: Entity) -> error::Result<()> {
    app_mut(|app| {
        app.world_mut()
            .run_system_cached_with(compute::destroy_compute, entity)
            .unwrap()
    })
}

// --- Font API ---

/// Load a font file and return a font entity handle.
///
/// Reading fonts from the filesystem is not available on wasm; callers should
/// register font bytes through another path there.
pub fn font_load(path: &str, size: Option<f32>) -> error::Result<Entity> {
    use text::font::{Font, TextContext};

    #[cfg(target_arch = "wasm32")]
    {
        let _ = (path, size);
        return Err(error::ProcessingError::FontLoadError(
            "loading fonts from a file is not supported on wasm".to_string(),
        ));
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        use processing_core::config::Config;

        app_mut(|app| {
            // read through the asset server, so paths resolve like images do
            let asset_path = asset::asset_path(app.world().resource::<Config>(), path);
            let source = asset_path.source().clone_owned();
            let server = app.world().resource::<AssetServer>().clone();
            let failed = |e: &dyn std::fmt::Display| {
                error::ProcessingError::FontLoadError(format!("{path}: {e}"))
            };
            let data = bevy::tasks::block_on(async {
                let source = server.get_source(source).map_err(|e| failed(&e))?;
                let mut reader = source
                    .reader()
                    .read(asset_path.path_cow().clone_owned())
                    .await
                    .map_err(|e| failed(&e))?;
                let mut data = Vec::new();
                reader
                    .read_to_end(&mut data)
                    .await
                    .map_err(|e| failed(&e))?;
                error::Result::Ok(data)
            })?;

            let text_cx = app.world().resource::<TextContext>().clone();
            let family_name =
                text_cx
                    .load_font(data)
                    .ok_or(error::ProcessingError::FontLoadError(
                        "Could not determine font family name".to_string(),
                    ))?;
            let entity = app.world_mut().spawn(Font { family_name, size }).id();
            Ok(entity)
        })
    }
}

/// Create a font handle for a family name; an unknown family falls back to the default font.
pub fn font_create(name: &str, size: Option<f32>) -> error::Result<Entity> {
    use text::font::{DEFAULT_FONT_FAMILY, Font, TextContext};

    app_mut(|app| {
        let text_cx = app.world().resource::<TextContext>().clone();
        let family_name = text_cx.resolve_family(name).unwrap_or_else(|| {
            warn!("font {name:?} is not installed, using the default font");
            DEFAULT_FONT_FAMILY.to_string()
        });
        let entity = app.world_mut().spawn(Font { family_name, size }).id();
        Ok(entity)
    })
}

/// List all available font family names (system + registered).
pub fn font_list() -> error::Result<Vec<String>> {
    use text::font::TextContext;

    app_mut(|app| {
        let text_cx = app.world().resource::<TextContext>().clone();
        Ok(text_cx.list_fonts())
    })
}

/// Query variable font axes for a loaded font.
pub fn font_variations(font_entity: Entity) -> error::Result<Vec<text::font::FontAxisInfo>> {
    use text::font::TextContext;

    app_mut(|app| {
        let font = app.world().get::<text::font::Font>(font_entity).ok_or(
            error::ProcessingError::InvalidArgument("Invalid font entity".to_string()),
        )?;
        let family = font.family_name.clone();
        let text_cx = app.world().resource::<TextContext>().clone();
        Ok(text_cx.font_variations(&family))
    })
}

/// Query font metadata for a loaded font.
pub fn font_metadata(font_entity: Entity) -> error::Result<text::font::FontMetadata> {
    use text::font::TextContext;

    app_mut(|app| {
        let font = app.world().get::<text::font::Font>(font_entity).ok_or(
            error::ProcessingError::InvalidArgument("Invalid font entity".to_string()),
        )?;
        let family = font.family_name.clone();
        let text_cx = app.world().resource::<TextContext>().clone();
        text_cx
            .font_metadata(&family)
            .ok_or(error::ProcessingError::InvalidArgument(format!(
                "Font family '{}' not found",
                family
            )))
    })
}

// --- Text API ---

pub fn graphics_text_font(
    graphics_entity: Entity,
    font_entity: Option<Entity>,
) -> error::Result<()> {
    graphics_record_command(graphics_entity, DrawCommand::TextFont(font_entity))
}

/// Sets the font by family name; an unknown family falls back to the default font.
pub fn graphics_text_font_family(graphics_entity: Entity, name: &str) -> error::Result<()> {
    use text::font::{DEFAULT_FONT_FAMILY, TextContext};

    let family = app_mut(|app| {
        let text_cx = app.world().resource::<TextContext>().clone();
        Ok(text_cx.resolve_family(name).unwrap_or_else(|| {
            warn_once!("font {name:?} is not installed, using the default font");
            DEFAULT_FONT_FAMILY.to_string()
        }))
    })?;
    graphics_record_command(graphics_entity, DrawCommand::TextFontFamily(family))
}

/// The current text size, including changes queued this frame.
pub fn graphics_text_size(graphics_entity: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let (params, _) = text_query_state(app, graphics_entity, None, None)?;
        Ok(params.text_size)
    })
}

pub fn graphics_text_style(graphics_entity: Entity, style: u8) -> error::Result<()> {
    use render::command::TextStyle;
    graphics_record_command(
        graphics_entity,
        DrawCommand::TextStyle(TextStyle::from(style)),
    )
}

pub fn graphics_text_align(graphics_entity: Entity, h: u8, v: u8) -> error::Result<()> {
    use render::command::{TextAlignH, TextAlignV};
    graphics_record_command(
        graphics_entity,
        DrawCommand::TextAlign {
            h: TextAlignH::from(h),
            v: TextAlignV::from(v),
        },
    )
}

pub fn graphics_text_wrap(graphics_entity: Entity, mode: u8) -> error::Result<()> {
    use render::command::TextWrapMode;
    graphics_record_command(
        graphics_entity,
        DrawCommand::TextWrap(TextWrapMode::from(mode)),
    )
}

pub fn graphics_text_weight(graphics_entity: Entity, weight: f32) -> error::Result<()> {
    graphics_record_command(graphics_entity, DrawCommand::TextWeight(weight))
}

fn parse_tag(tag: &str) -> error::Result<[u8; 4]> {
    let bytes = tag.as_bytes();
    if bytes.len() != 4 {
        return Err(error::ProcessingError::InvalidArgument(format!(
            "Font tag must be exactly 4 characters, got '{}'",
            tag
        )));
    }
    Ok([bytes[0], bytes[1], bytes[2], bytes[3]])
}

pub fn graphics_text_variation(
    graphics_entity: Entity,
    tag: &str,
    value: f32,
) -> error::Result<()> {
    let tag = parse_tag(tag)?;
    graphics_record_command(graphics_entity, DrawCommand::TextVariation { tag, value })
}

pub fn graphics_clear_text_variations(graphics_entity: Entity) -> error::Result<()> {
    graphics_record_command(graphics_entity, DrawCommand::ClearTextVariations)
}

pub fn graphics_text_feature(graphics_entity: Entity, tag: &str, value: u16) -> error::Result<()> {
    let tag = parse_tag(tag)?;
    graphics_record_command(graphics_entity, DrawCommand::TextFeature { tag, value })
}

pub fn graphics_no_text_feature(graphics_entity: Entity, tag: &str) -> error::Result<()> {
    let tag = parse_tag(tag)?;
    graphics_record_command(graphics_entity, DrawCommand::NoTextFeature { tag })
}

pub fn graphics_clear_text_features(graphics_entity: Entity) -> error::Result<()> {
    graphics_record_command(graphics_entity, DrawCommand::ClearTextFeatures)
}

pub fn graphics_text_glyph_colors(
    graphics_entity: Entity,
    colors: Vec<Color>,
) -> error::Result<()> {
    graphics_record_command(graphics_entity, DrawCommand::TextGlyphColors(colors))
}

/// Snapshot a graphics entity's text state and the shared `TextContext`.
fn text_query_state(
    app: &mut App,
    graphics_entity: Entity,
    max_w: Option<f32>,
    max_h: Option<f32>,
) -> error::Result<(
    render::primitive::text::OwnedTextParams,
    text::font::TextContext,
)> {
    let world = app.world_mut();
    let (start, mut style) = match world
        .get_mut::<render::command::CommandBuffer>(graphics_entity)
        .and_then(|mut buffer| buffer.recorded_style.take())
    {
        Some(recorded) => (recorded.command_count, recorded.state),
        None => (
            0,
            world
                .get::<render::RenderState>(graphics_entity)
                .ok_or(error::ProcessingError::GraphicsNotFound)?
                .style
                .clone(),
        ),
    };
    // text style commands are queued until the next flush
    let world = app.world();
    let mut end = start;
    if let Some(buffer) = world.get::<render::command::CommandBuffer>(graphics_entity) {
        for cmd in buffer.commands.iter().skip(start) {
            match cmd {
                DrawCommand::PushStyle => style.push(),
                DrawCommand::PopStyle => style.pop(),
                cmd => render::apply_text_style_command(&mut style, cmd.clone(), |entity| {
                    world
                        .get::<text::font::Font>(entity)
                        .map(|f| (f.family_name.clone(), f.size))
                }),
            }
        }
        end = buffer.commands.len();
    }
    let params = render::primitive::text::OwnedTextParams::from_style(&style, max_w, max_h);
    let text_cx = world.resource::<text::font::TextContext>().clone();
    if end > 0
        && let Some(mut buffer) = app
            .world_mut()
            .get_mut::<render::command::CommandBuffer>(graphics_entity)
    {
        buffer.recorded_style = Some(render::command::Recorded {
            command_count: end,
            state: style,
        });
    }
    Ok((params, text_cx))
}

pub fn graphics_text_to_paths(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
) -> error::Result<Vec<Vec<render::primitive::text::PathCommand>>> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_to_paths(
            content,
            x,
            y,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_to_contours(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
) -> error::Result<Vec<Vec<render::primitive::text::PathCommand>>> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_to_contours(
            content,
            x,
            y,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_to_points(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
    sample_factor: Option<f32>,
) -> error::Result<Vec<[f32; 2]>> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_to_points(
            content,
            x,
            y,
            sample_factor.unwrap_or(render::primitive::text::DEFAULT_SAMPLE_FACTOR),
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_to_model(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
    depth: f32,
) -> error::Result<Mesh> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_to_model(
            content,
            x,
            y,
            depth,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_width(graphics_entity: Entity, content: &str) -> error::Result<f32> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_width(
            content,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_ascent(graphics_entity: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_ascent(
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_descent(graphics_entity: Entity) -> error::Result<f32> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_descent(
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_bounds(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
    max_w: Option<f32>,
    max_h: Option<f32>,
) -> error::Result<[f32; 4]> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, max_w, max_h)?;
        Ok(render::primitive::text::text_bounds(
            content,
            x,
            y,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_line_count(graphics_entity: Entity, content: &str) -> error::Result<usize> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, None, None)?;
        Ok(render::primitive::text::text_line_count(
            content,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_lines(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
    max_w: Option<f32>,
    max_h: Option<f32>,
) -> error::Result<Vec<render::primitive::text::TextLineInfo>> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, max_w, max_h)?;
        Ok(render::primitive::text::text_lines(
            content,
            x,
            y,
            &params.as_params(),
            &text_cx,
        ))
    })
}

pub fn graphics_text_glyph_rects(
    graphics_entity: Entity,
    content: &str,
    x: f32,
    y: f32,
    max_w: Option<f32>,
    max_h: Option<f32>,
) -> error::Result<Vec<render::primitive::text::TextGlyphInfo>> {
    app_mut(|app| {
        let (params, text_cx) = text_query_state(app, graphics_entity, max_w, max_h)?;
        Ok(render::primitive::text::text_glyph_rects(
            content,
            x,
            y,
            &params.as_params(),
            &text_cx,
        ))
    })
}
