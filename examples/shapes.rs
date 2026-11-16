use processing_glfw::GlfwContext;
use std::f32::consts::PI;

use bevy::math::Vec3;
use processing::prelude::*;
use processing_render::render::command::DrawCommand;

fn main() {
    sketch().unwrap();
    exit(0).unwrap();
}

fn sketch() -> error::Result<()> {
    let mut glfw_ctx = GlfwContext::new(600, 600, false)?;
    init(Config::default())?;

    let surface = glfw_ctx.create_surface(600, 600, false)?;
    let graphics = graphics_create(surface, 600, 600, TextureFormat::Rgba16Float)?;

    let mut t: f32 = 0.0;

    while glfw_ctx.poll_events() {
        graphics_begin_draw(graphics)?;

        graphics_record_command(
            graphics,
            DrawCommand::BackgroundColor(bevy::color::Color::srgb(0.92, 0.90, 0.87)),
        )?;

        graphics_record_command(
            graphics,
            DrawCommand::Fill(bevy::color::Color::srgba(0.2, 0.3, 0.5, 0.25)),
        )?;
        graphics_record_command(graphics, DrawCommand::StrokeWeight(1.5))?;
        graphics_record_command(
            graphics,
            DrawCommand::StrokeColor(bevy::color::Color::srgb(0.15, 0.2, 0.35)),
        )?;

        let n = 8;
        graphics_record_command(
            graphics,
            DrawCommand::BeginShape {
                kind: ShapeKind::Polygon,
            },
        )?;

        for i in 0..n + 3 {
            let idx = (i + n - 1) % n;
            let angle = idx as f32 * 2.0 * PI / n as f32;
            let r = 100.0 + 30.0 * (t * 2.0 + idx as f32 * 0.8).sin();
            graphics_record_command(
                graphics,
                DrawCommand::ShapeCurveVertex {
                    to: Vec3::new(170.0 + r * angle.cos(), 200.0 + r * angle.sin(), 0.0),
                },
            )?;
        }

        graphics_record_command(graphics, DrawCommand::EndShape { close: true })?;

        graphics_record_command(
            graphics,
            DrawCommand::Fill(bevy::color::Color::srgba(0.15, 0.5, 0.3, 0.2)),
        )?;
        graphics_record_command(graphics, DrawCommand::StrokeWeight(1.0))?;
        graphics_record_command(
            graphics,
            DrawCommand::StrokeColor(bevy::color::Color::srgb(0.1, 0.35, 0.2)),
        )?;

        let pcx = 430.0;
        let pcy = 200.0;
        let s = 70.0 + 10.0 * (t * 1.5).sin();

        graphics_record_command(
            graphics,
            DrawCommand::BeginShape {
                kind: ShapeKind::Polygon,
            },
        )?;
        graphics_record_command(
            graphics,
            DrawCommand::ShapeVertex {
                position: Vec3::new(pcx, pcy - s, 0.0),
                uv: None,
            },
        )?;
        graphics_record_command(
            graphics,
            DrawCommand::ShapeBezierVertex {
                c1: Vec3::new(pcx + s, pcy - s, 0.0),
                c2: Vec3::new(pcx + s, pcy + s, 0.0),
                to: Vec3::new(pcx, pcy + s, 0.0),
            },
        )?;
        graphics_record_command(
            graphics,
            DrawCommand::ShapeBezierVertex {
                c1: Vec3::new(pcx - s, pcy + s, 0.0),
                c2: Vec3::new(pcx - s, pcy - s, 0.0),
                to: Vec3::new(pcx, pcy - s, 0.0),
            },
        )?;
        graphics_record_command(graphics, DrawCommand::EndShape { close: true })?;

        graphics_record_command(
            graphics,
            DrawCommand::Fill(bevy::color::Color::srgba(0.8, 0.35, 0.1, 0.15)),
        )?;
        graphics_record_command(graphics, DrawCommand::NoStroke)?;

        graphics_record_command(
            graphics,
            DrawCommand::BeginShape {
                kind: ShapeKind::TriangleFan,
            },
        )?;
        graphics_record_command(
            graphics,
            DrawCommand::ShapeVertex {
                position: Vec3::new(170.0, 450.0, 0.0),
                uv: None,
            },
        )?;
        for i in 0..=16 {
            let angle = i as f32 * 2.0 * PI / 16.0;
            let r = 60.0 + 20.0 * (t * 3.0 + angle * 2.0).sin();
            graphics_record_command(
                graphics,
                DrawCommand::ShapeVertex {
                    position: Vec3::new(170.0 + r * angle.cos(), 450.0 + r * angle.sin(), 0.0),
                    uv: None,
                },
            )?;
        }
        graphics_record_command(graphics, DrawCommand::EndShape { close: true })?;

        graphics_record_command(
            graphics,
            DrawCommand::Fill(bevy::color::Color::srgba(0.5, 0.2, 0.6, 0.2)),
        )?;
        graphics_record_command(graphics, DrawCommand::StrokeWeight(0.5))?;
        graphics_record_command(
            graphics,
            DrawCommand::StrokeColor(bevy::color::Color::srgba(0.3, 0.1, 0.4, 0.4)),
        )?;

        graphics_record_command(
            graphics,
            DrawCommand::BeginShape {
                kind: ShapeKind::TriangleStrip,
            },
        )?;
        for i in 0..16 {
            let x = 320.0 + i as f32 * 17.0;
            let wave = 30.0 * (t * 2.0 + i as f32 * 0.4).sin();
            graphics_record_command(
                graphics,
                DrawCommand::ShapeVertex {
                    position: Vec3::new(x, 420.0 + wave, 0.0),
                    uv: None,
                },
            )?;
            graphics_record_command(
                graphics,
                DrawCommand::ShapeVertex {
                    position: Vec3::new(x, 480.0 + wave, 0.0),
                    uv: None,
                },
            )?;
        }
        graphics_record_command(graphics, DrawCommand::EndShape { close: false })?;

        graphics_end_draw(graphics)?;
        t += 0.02;
    }

    Ok(())
}
