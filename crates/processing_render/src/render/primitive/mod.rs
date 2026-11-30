mod arc;
mod curves;
mod ellipse;
mod line;
mod quad;
mod rect;
mod shape;
mod shape3d;
pub mod text;
mod triangle;

pub use arc::{arc_fill, arc_stroke};
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
pub use curves::{bezier, curve};
pub use ellipse::ellipse;
pub use line::line;
use lyon::{
    path::Path,
    tessellation::{
        FillOptions, FillRule, FillTessellator, LineCap, LineJoin, StrokeOptions, StrokeTessellator,
    },
};
pub use quad::quad;
pub use rect::rect;
pub use shape::{
    ShapeBuilder, VertexStyle, VertexType, build_shape_fill, build_shape_lines, build_shape_stroke,
};
pub use shape3d::{
    box_mesh, capsule_mesh, cone_mesh, conical_frustum_mesh, cylinder_mesh, grid_mesh, plane_mesh,
    sphere_mesh, tetrahedron_mesh, torus_mesh,
};
pub use triangle::triangle;

use super::command::{StrokeCapMode, StrokeJoinMode};
use super::mesh_builder::{MeshBuilder, MeshVertex};

pub enum TessellationMode {
    Fill,
    Stroke(f32),
}

#[derive(Debug, Clone, Copy)]
pub struct StrokeConfig {
    pub line_cap: StrokeCapMode,
    pub line_join: StrokeJoinMode,
}

impl Default for StrokeConfig {
    fn default() -> Self {
        Self {
            line_cap: StrokeCapMode::Round,
            line_join: StrokeJoinMode::Round,
        }
    }
}

impl StrokeCapMode {
    pub fn to_lyon(self) -> LineCap {
        match self {
            Self::Round => LineCap::Round,
            // lyon's naming is swapped vs processing:
            // processing SQUARE = flush at endpoint = lyon Butt
            // processing PROJECT = extends past endpoint = lyon Square
            Self::Square => LineCap::Butt,
            Self::Project => LineCap::Square,
        }
    }
}

impl StrokeJoinMode {
    pub fn to_lyon(self) -> LineJoin {
        match self {
            Self::Round => LineJoin::Round,
            Self::Miter => LineJoin::Miter,
            Self::Bevel => LineJoin::Bevel,
        }
    }
}

pub fn tessellate_path(
    mesh: &mut Mesh,
    path: &Path,
    color: Color,
    mode: TessellationMode,
    stroke_config: &StrokeConfig,
) {
    let mut builder = MeshBuilder::new(mesh, color);
    match mode {
        TessellationMode::Fill => {
            let mut tessellator = FillTessellator::new();
            tessellator
                .tessellate_path(path, &FillOptions::default(), &mut builder)
                .unwrap_or_else(|error| debug!("shape not tessellated: {error:?}"));
        }
        TessellationMode::Stroke(weight) => {
            let mut tessellator = StrokeTessellator::new();
            let options = StrokeOptions::default()
                .with_line_width(weight)
                .with_line_cap(stroke_config.line_cap.to_lyon())
                .with_line_join(stroke_config.line_join.to_lyon());

            tessellator
                .tessellate_path(path, &options, &mut builder)
                .unwrap_or_else(|error| debug!("shape not tessellated: {error:?}"));
        }
    }
}

/// How wide a path with per-vertex colors is stroked.
#[derive(Debug, Clone, Copy)]
pub enum StrokeWeight {
    Constant(f32),
    /// the path's fifth attribute, interpolated along each segment
    PerVertex,
}

/// Fills a path through a vertex map.
pub fn tessellate_mapped_fill(
    mesh: &mut Mesh,
    path: &Path,
    map: &dyn Fn(lyon::math::Point, &[f32]) -> MeshVertex,
) {
    // the tessellator winds its triangles against the plane normal the vertices carry
    let mut builder = MeshBuilder::with_vertex_map(mesh, map).reversed();
    // like P3D, an overlap is filled and a hole is a contour wound the other way
    let options = FillOptions::default().with_fill_rule(FillRule::NonZero);
    FillTessellator::new()
        .tessellate_with_ids(path.id_iter(), path, Some(path), &options, &mut builder)
        .unwrap_or_else(|error| debug!("shape not tessellated: {error:?}"));
}

/// Strokes a path whose endpoints carry linear [r, g, b, a] and a weight.
pub fn tessellate_colored_stroke(
    mesh: &mut Mesh,
    path: &Path,
    weight: StrokeWeight,
    stroke_config: &StrokeConfig,
) {
    let options = StrokeOptions::default()
        .with_line_cap(stroke_config.line_cap.to_lyon())
        .with_line_join(stroke_config.line_join.to_lyon());
    let options = match weight {
        StrokeWeight::Constant(weight) => options.with_line_width(weight),
        // the attribute scales the line width
        StrokeWeight::PerVertex => options.with_line_width(1.0).with_variable_line_width(4),
    };
    let mut builder = MeshBuilder::with_path_colors(mesh);
    StrokeTessellator::new()
        .tessellate_with_ids(path.id_iter(), path, Some(path), &options, &mut builder)
        .unwrap_or_else(|error| debug!("shape not tessellated: {error:?}"));
}

pub fn empty_mesh() -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );

    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new());
    mesh.insert_indices(Indices::U32(Vec::new()));

    mesh
}
