use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use processing_glfw::GlfwContext;

use bevy::color::Color;
use bevy::math::Vec3;
use bevy::prelude::Entity;
use processing::prelude::*;
use processing_render::render::command::DrawCommand;

const WARMUP: u32 = 30;
const FRAMES: u32 = 300;

static UPDATES: AtomicU64 = AtomicU64::new(0);

fn count_update() {
    UPDATES.fetch_add(1, Ordering::Relaxed);
}

fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn main() {
    if let Err(e) = sketch() {
        eprintln!("Sketch error: {e:?}");
        exit(1).unwrap();
    }
    exit(0).unwrap();
}

fn sketch() -> error::Result<()> {
    let particle_count: u32 = env("BENCH_PARTICLES", 100_000);
    let systems: usize = env("BENCH_SYSTEMS", 1);
    let extra: usize = env("BENCH_GRAPHICS", 0);
    let step_first = std::env::var("BENCH_ORDER").is_ok_and(|v| v == "step_draw");
    let sync = std::env::var_os("BENCH_SYNC").is_some();

    let mut glfw_ctx = GlfwContext::new(800, 600, false)?;
    init(Config::default())?;
    let target = surface_create_offscreen(800, 600, 1.0, TextureFormat::Rgba8UnormSrgb)?;
    let main = graphics_create(target, 800, 600, TextureFormat::Rgba8UnormSrgb)?;
    graphics_mode_3d(main)?;
    transform_set_position(main, Vec3::new(0.0, 0.0, 30.0))?;
    transform_look_at(main, Vec3::ZERO)?;

    processing_core::app_mut(|app| {
        app.add_systems(bevy::app::Last, count_update);
        Ok(())
    })?;

    let position = geometry_attribute_position();
    let particle = geometry_box(0.05, 0.05, 0.05)?;
    let mut seed = 1u32;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32 * 20.0 - 10.0
    };
    let particles: Vec<Entity> = (0..systems)
        .map(|_| {
            let p = particles_create(particle_count, vec![position])?;
            let buffer =
                particles_buffer(p, position)?.ok_or(error::ProcessingError::ParticlesNotFound)?;
            let mut bytes = Vec::with_capacity(particle_count as usize * 12);
            for _ in 0..particle_count {
                for v in [random(), random(), random()] {
                    bytes.extend_from_slice(&f32::to_le_bytes(v));
                }
            }
            buffer_write(buffer, bytes)?;
            Ok(p)
        })
        .collect::<error::Result<_>>()?;
    let noise = particles_kernel_noise()?;
    compute_set(noise, "scale", shader_value::ShaderValue::Float(0.25))?;
    compute_set(noise, "strength", shader_value::ShaderValue::Float(0.002))?;

    let layers: Vec<(Entity, Entity)> = (0..extra)
        .map(|_| {
            let surface = surface_create_offscreen(160, 120, 1.0, TextureFormat::Rgba8UnormSrgb)?;
            let graphics = graphics_create(surface, 160, 120, TextureFormat::Rgba8UnormSrgb)?;
            Ok((graphics, surface))
        })
        .collect::<error::Result<_>>()?;

    let mut frame = 0u32;
    let mut start = Instant::now();
    let mut updates_at_start = 0;
    while glfw_ctx.poll_events() {
        if frame == WARMUP {
            start = Instant::now();
            updates_at_start = UPDATES.load(Ordering::Relaxed);
        }
        for (i, &(graphics, _)) in layers.iter().enumerate() {
            graphics_begin_draw(graphics)?;
            graphics_record_command(graphics, DrawCommand::BackgroundColor(Color::BLACK))?;
            graphics_record_command(graphics, DrawCommand::Fill(Color::WHITE))?;
            let x = 80.0 + 40.0 * (frame as f32 * 0.05 + i as f32).sin();
            graphics_record_command(
                graphics,
                DrawCommand::Ellipse {
                    cx: x,
                    cy: 60.0,
                    w: 30.0,
                    h: 30.0,
                },
            )?;
            graphics_end_draw(graphics)?;
        }

        graphics_begin_draw(main)?;
        graphics_record_command(main, DrawCommand::BackgroundColor(Color::BLACK))?;
        graphics_ambient_light(main, Color::WHITE, 1.0)?;
        compute_set(
            noise,
            "time",
            shader_value::ShaderValue::Float(frame as f32 * 0.01),
        )?;
        for &p in &particles {
            let draw = DrawCommand::Particles {
                particles: p,
                geometry: Some(particle),
                topology: Default::default(),
            };
            if step_first {
                particles_apply(p, noise)?;
                graphics_record_command(main, draw)?;
            } else {
                graphics_record_command(main, draw)?;
                particles_apply(p, noise)?;
            }
        }
        for (i, &(_, surface)) in layers.iter().enumerate() {
            graphics_record_command(
                main,
                DrawCommand::Image {
                    entity: surface,
                    dx: (i % 10) as f32 * 80.0,
                    dy: (i / 10) as f32 * 60.0,
                    d_width: Some(80.0),
                    d_height: Some(60.0),
                    sx: None,
                    sy: None,
                    s_width: None,
                    s_height: None,
                },
            )?;
        }
        graphics_end_draw(main)?;
        graphics_flush(main)?;
        if sync {
            processing_core::app_mut(|app| {
                let device = app
                    .sub_app(bevy::render::RenderApp)
                    .world()
                    .resource::<bevy::render::renderer::RenderDevice>()
                    .clone();
                let _ = device.poll(bevy::render::render_resource::PollType::wait_indefinitely());
                Ok(())
            })?;
        }
        frame += 1;
        if frame == WARMUP + FRAMES {
            let ms = start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64;
            let updates =
                (UPDATES.load(Ordering::Relaxed) - updates_at_start) as f64 / FRAMES as f64;
            let order = if step_first { "step_draw" } else { "draw_step" };
            println!(
                "RESULT {order} particles={particle_count} systems={systems} graphics={extra} sync={sync}: {ms:.2} ms/frame, {updates:.1} updates/frame"
            );
            break;
        }
    }
    Ok(())
}
