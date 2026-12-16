use std::time::Instant;

use processing_glfw::GlfwContext;

use bevy::prelude::{Color, Entity};
use processing::prelude::*;
use processing_render::render::command::DrawCommand;

const WARMUP: u32 = 30;
const FRAMES: u32 = 300;

fn main() {
    if let Err(e) = sketch() {
        eprintln!("Sketch error: {e:?}");
        exit(1).unwrap();
    }
    exit(0).unwrap();
}

mod profile {
    use std::{
        collections::HashMap,
        fmt::Write,
        sync::Mutex,
        time::{Duration, Instant},
    };

    use tracing::{
        Subscriber,
        field::{Field, Visit},
        span,
    };
    use tracing_subscriber::{Layer, layer::Context, registry::LookupSpan};

    pub static TOTALS: Mutex<Option<HashMap<String, (Duration, u64)>>> = Mutex::new(None);

    struct Label(String);
    struct Entered(Instant);

    struct NameVisitor(String);
    impl Visit for NameVisitor {
        fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
            if field.name() == "name" {
                let _ = write!(self.0, " {value:?}");
            }
        }
        fn record_str(&mut self, field: &Field, value: &str) {
            if field.name() == "name" {
                let _ = write!(self.0, " {value}");
            }
        }
    }

    pub struct Totals;
    impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Totals {
        fn on_new_span(&self, attrs: &span::Attributes<'_>, id: &span::Id, ctx: Context<'_, S>) {
            let mut visitor = NameVisitor(attrs.metadata().name().to_string());
            attrs.record(&mut visitor);
            if let Some(span) = ctx.span(id) {
                span.extensions_mut().insert(Label(visitor.0));
            }
        }
        fn on_enter(&self, id: &span::Id, ctx: Context<'_, S>) {
            if let Some(span) = ctx.span(id) {
                span.extensions_mut().replace(Entered(Instant::now()));
            }
        }
        fn on_exit(&self, id: &span::Id, ctx: Context<'_, S>) {
            let Some(span) = ctx.span(id) else { return };
            let ext = span.extensions();
            let (Some(label), Some(entered)) = (ext.get::<Label>(), ext.get::<Entered>()) else {
                return;
            };
            let label = Label(label.0.clone());
            let entered = Entered(entered.0);
            drop(ext);
            let elapsed = entered.0.elapsed();
            let mut key = label.0.clone();
            if [
                "Device::create_buffer",
                "Device::create_bind_group",
                "Queue::write_buffer",
            ]
            .contains(&key.as_str())
            {
                let owner = span
                    .scope()
                    .skip(1)
                    .find_map(|parent| {
                        let ext = parent.extensions();
                        ext.get::<Label>()
                            .filter(|l| l.0.starts_with("system "))
                            .map(|l| l.0.clone())
                    })
                    .unwrap_or_else(|| "?".into());
                key = format!("{key} @ {owner}");
            }
            let mut totals = TOTALS.lock().unwrap();
            if let Some(totals) = totals.as_mut() {
                let entry = totals.entry(key).or_default();
                entry.0 += elapsed;
                entry.1 += 1;
            }
        }
    }

    pub fn install() {
        use tracing_subscriber::layer::SubscriberExt;
        let subscriber = tracing_subscriber::registry().with(Totals);
        tracing::subscriber::set_global_default(subscriber).unwrap();
    }

    pub fn start() {
        *TOTALS.lock().unwrap() = Some(HashMap::new());
    }

    pub fn report(frames: u32) {
        let totals = TOTALS.lock().unwrap().take().unwrap_or_default();
        let mut rows: Vec<_> = totals.into_iter().collect();
        rows.sort_by_key(|row| std::cmp::Reverse(row.1.0));
        for (name, (total, count)) in rows.into_iter().take(70) {
            println!(
                "{:8.3} ms/frame {:7} calls/frame  {}",
                total.as_secs_f64() * 1000.0 / frames as f64,
                count / frames as u64,
                name
            );
        }
    }
}

mod events {
    use std::sync::atomic::{AtomicU64, Ordering};

    use bevy::{
        asset::AssetEvent, ecs::message::MessageReader, image::Image, mesh::Mesh, prelude::*,
    };
    use processing_render::render::material::ProcessingExtendedMaterial;

    pub static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];

    fn tally<A: Asset>(reader: &mut MessageReader<AssetEvent<A>>, added: usize, modified: usize) {
        for event in reader.read() {
            match event {
                AssetEvent::Added { .. } => COUNTS[added].fetch_add(1, Ordering::Relaxed),
                AssetEvent::Modified { .. } => COUNTS[modified].fetch_add(1, Ordering::Relaxed),
                _ => 0,
            };
        }
    }

    pub fn count(
        mut images: MessageReader<AssetEvent<Image>>,
        mut meshes: MessageReader<AssetEvent<Mesh>>,
        mut materials: MessageReader<AssetEvent<ProcessingExtendedMaterial>>,
    ) {
        tally(&mut images, 0, 1);
        tally(&mut meshes, 2, 3);
        tally(&mut materials, 4, 5);
    }

    pub fn reset() {
        for c in &COUNTS {
            c.store(0, Ordering::Relaxed);
        }
    }

    pub fn report(frames: u32) {
        let names = [
            "image added",
            "image modified",
            "mesh added",
            "mesh modified",
            "material added",
            "material modified",
        ];
        for (name, c) in names.iter().zip(&COUNTS) {
            println!(
                "EVENTS {:6.1}/frame {name}",
                c.load(Ordering::Relaxed) as f64 / frames as f64
            );
        }
    }
}

fn sketch() -> error::Result<()> {
    let profiling = std::env::var_os("BENCH_PROFILE").is_some();
    if profiling {
        profile::install();
    }
    let mut glfw_ctx = GlfwContext::new(800, 600, false)?;
    init(Config::default())?;
    let surface = glfw_ctx.create_surface(800, 600, false)?;
    let window = if std::env::var_os("BENCH_WINDOW").is_some() {
        graphics_create(surface, 800, 600, TextureFormat::Rgba16Float)?
    } else {
        let target = surface_create_offscreen(800, 600, 1.0, TextureFormat::Rgba8UnormSrgb)?;
        graphics_create(target, 800, 600, TextureFormat::Rgba8UnormSrgb)?
    };

    processing_core::app_mut(|app| {
        app.add_systems(bevy::app::Last, events::count);
        let world = app.world_mut();
        let mut windows = world.query::<&mut bevy::window::Window>();
        for mut window in windows.iter_mut(world) {
            window.present_mode = bevy::window::PresentMode::AutoNoVsync;
        }
        Ok(())
    })?;

    let count: usize = std::env::var("BENCH_GRAPHICS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(20);
    let columns = (count as f32).sqrt().ceil() as usize;
    let rows = count.div_ceil(columns);
    let (cell_w, cell_h) = (800.0 / columns as f32, 600.0 / rows as f32);

    let size: (u32, u32) = std::env::var("BENCH_SIZE")
        .ok()
        .and_then(|s| {
            let (w, h) = s.split_once('x')?;
            Some((w.parse().ok()?, h.parse().ok()?))
        })
        .unwrap_or((160, 120));
    let light_range: f32 = std::env::var("BENCH_RANGE")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(60.0);
    let layers: Vec<(Entity, Entity)> = (0..count)
        .map(|_| {
            let surface =
                surface_create_offscreen(size.0, size.1, 1.0, TextureFormat::Rgba8UnormSrgb)?;
            let graphics = graphics_create(surface, size.0, size.1, TextureFormat::Rgba8UnormSrgb)?;
            Ok((graphics, surface))
        })
        .collect::<error::Result<_>>()?;

    let segments: usize = std::env::var("BENCH_SEGMENTS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let light_count: usize = std::env::var("BENCH_LIGHTS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    let lights: Vec<Vec<Entity>> = layers
        .iter()
        .map(|&(graphics, _)| {
            if light_count == 0 {
                return Ok(Vec::new());
            }
            graphics_mode_3d(graphics)?;
            (0..light_count)
                .map(|j| {
                    let falloff = processing_render::light::Falloff {
                        reach: Some(light_range * 0.5),
                        exponent: 2.0,
                        range: Some(light_range),
                    };
                    let hue = j as f32 / light_count as f32;
                    let light = light_create_point(
                        graphics,
                        Color::hsl(hue * 360.0, 0.8, 0.5),
                        1.0,
                        falloff,
                        1.0,
                    )?;
                    let side = (light_count as f32).sqrt().ceil() as usize;
                    let (w, h) = (size.0 as f32, size.1 as f32);
                    let x = ((j % side) as f32 + 0.5) / side as f32 * w - w * 0.5;
                    let y = ((j / side) as f32 + 0.5) / side as f32 * h - h * 0.5;
                    transform_set_position(light, bevy::math::Vec3::new(x, y, light_range * 0.3))?;
                    Ok(light)
                })
                .collect()
        })
        .collect::<error::Result<_>>()?;

    if let Ok(mode) = std::env::var("BENCH_CLUSTER") {
        processing_core::app_mut(|app| {
            use bevy::light::cluster::ClusterConfig;
            let config = match mode.as_str() {
                "single" => ClusterConfig::Single,
                _ => ClusterConfig::default(),
            };
            for &(graphics, _) in &layers {
                app.world_mut().entity_mut(graphics).insert(config);
            }
            Ok(())
        })?;
    }

    let mut frame = 0u32;
    let mut start = Instant::now();
    while glfw_ctx.poll_events() {
        if frame == WARMUP {
            start = Instant::now();
            if profiling {
                profile::start();
            }
            events::reset();
        }
        graphics_begin_draw(window)?;
        graphics_record_command(window, DrawCommand::BackgroundColor(Color::BLACK))?;
        for (i, &(graphics, surface)) in layers.iter().enumerate() {
            graphics_begin_draw(graphics)?;
            let shade = (i % 10) as f32 / 10.0;
            for _ in 1..segments {
                graphics_record_command(
                    graphics,
                    DrawCommand::BackgroundColor(Color::srgb(0.5, shade, 0.25)),
                )?;
                graphics_record_command(
                    graphics,
                    DrawCommand::Rect {
                        x: 10.0,
                        y: 10.0,
                        w: 40.0,
                        h: 40.0,
                        radii: [0.0; 4],
                    },
                )?;
            }
            graphics_record_command(
                graphics,
                DrawCommand::BackgroundColor(Color::srgb(shade, 0.25, 0.5)),
            )?;
            graphics_record_command(graphics, DrawCommand::NoStroke)?;
            graphics_record_command(graphics, DrawCommand::Fill(Color::WHITE))?;
            if light_count > 0 {
                for &light in &lights[i] {
                    graphics_record_command(graphics, DrawCommand::Light(light))?;
                }
                graphics_record_command(
                    graphics,
                    DrawCommand::Box {
                        width: size.0 as f32,
                        height: size.1 as f32,
                        depth: 1.0,
                    },
                )?;
            } else {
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
            }
            graphics_end_draw(graphics)?;
            graphics_record_command(
                window,
                DrawCommand::Image {
                    entity: surface,
                    dx: (i % columns) as f32 * cell_w,
                    dy: (i / columns) as f32 * cell_h,
                    d_width: Some(cell_w),
                    d_height: Some(cell_h),
                    sx: None,
                    sy: None,
                    s_width: None,
                    s_height: None,
                },
            )?;
        }
        graphics_end_draw(window)?;
        graphics_flush(window)?;
        frame += 1;
        if frame == WARMUP + FRAMES {
            let ms = start.elapsed().as_secs_f64() * 1000.0 / FRAMES as f64;
            println!("RESULT {count} graphics: {ms:.2} ms/frame");
            events::report(FRAMES);
            if profiling {
                profile::report(FRAMES);
            }
            break;
        }
    }
    Ok(())
}
