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
    math::{Affine3A, Vec3A},
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
pub use curves::{bezier, curve};
pub use ellipse::ellipse;
pub use line::line;
use lyon::{
    path::{Path, PathEvent},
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
use super::line::{LineEnd, LineMesh};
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
            line_join: StrokeJoinMode::Miter,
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

/// Where a primitive's path is drawn: a batch mesh or a line mesh.
pub trait PathSink {
    fn path(
        &mut self,
        path: &Path,
        color: Color,
        mode: TessellationMode,
        stroke_config: &StrokeConfig,
    );

    /// The batch mesh, for a primitive that writes a simple fill directly.
    fn mesh(&mut self) -> Option<&mut Mesh> {
        None
    }
}

impl PathSink for Mesh {
    fn path(
        &mut self,
        path: &Path,
        color: Color,
        mode: TessellationMode,
        stroke_config: &StrokeConfig,
    ) {
        tessellate_path(self, path, color, mode, stroke_config);
    }

    fn mesh(&mut self) -> Option<&mut Mesh> {
        Some(self)
    }
}

impl PathSink for LineMesh {
    /// Strokes only: segments along the flattened path.
    fn path(
        &mut self,
        path: &Path,
        color: Color,
        mode: TessellationMode,
        _stroke_config: &StrokeConfig,
    ) {
        let TessellationMode::Stroke(weight) = mode else {
            return;
        };
        let end = |point: lyon::math::Point| LineEnd {
            position: Vec3::new(point.x, point.y, 0.0),
            color,
            weight,
        };
        use lyon::path::iterator::PathIterator;
        for event in path.iter().flattened(self.flatten_tolerance()) {
            match event {
                PathEvent::Line { from, to } => self.segment(end(from), end(to)),
                PathEvent::End {
                    last,
                    first,
                    close: true,
                } => self.segment(end(last), end(first)),
                _ => {}
            }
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

/// Applies `transform` to the geometry from `first_vertex` and `first_index` on.
pub fn bake_transform(
    mesh: &mut Mesh,
    first_vertex: usize,
    first_index: usize,
    transform: Affine3A,
) {
    if transform == Affine3A::IDENTITY {
        return;
    }
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for position in positions.iter_mut().skip(first_vertex) {
            *position = transform.transform_point3(Vec3::from(*position)).to_array();
        }
    }
    let determinant = transform.matrix3.determinant();
    // normals follow the inverse transpose; a matrix that flattens space has none
    if determinant != 0.0
        && let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        let normal_matrix = transform.matrix3.inverse().transpose();
        for normal in normals.iter_mut().skip(first_vertex) {
            *normal = (normal_matrix * Vec3A::from(*normal))
                .normalize_or_zero()
                .to_array();
        }
    }
    // a mirroring matrix turns triangles inside out
    if determinant < 0.0
        && let Some(Indices::U32(indices)) = mesh.indices_mut()
    {
        let first_index = first_index.min(indices.len());
        for triangle in indices[first_index..].as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
    }
}

/// Orders a mesh's triangles from far to near along `forward`, so they blend back to front.
pub fn sort_triangles(mesh: &mut Mesh, forward: Vec3) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let Some(Indices::U32(indices)) = mesh.indices() else {
        return;
    };
    let depth = |triangle: &[u32; 3]| {
        let sum: Vec3 = triangle
            .iter()
            .map(|&index| Vec3::from(positions[index as usize]))
            .sum();
        sum.dot(forward)
    };
    let mut triangles = indices.as_chunks::<3>().0.to_vec();
    // stable, so triangles at one depth keep the order they were drawn in
    triangles.sort_by(|a, b| depth(b).total_cmp(&depth(a)));
    mesh.insert_indices(Indices::U32(triangles.into_flattened()));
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

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::PrimitiveTopology;

    #[test]
    fn sorting_draws_the_farthest_triangle_first_and_keeps_ties_in_order() {
        // four triangles at z = 0, -5, 0 and 3, seen looking down -z
        let depths = [0.0, -5.0, 0.0, 3.0];
        let positions: Vec<[f32; 3]> = depths
            .iter()
            .flat_map(|&z| [[0.0, 0.0, z], [1.0, 0.0, z], [0.0, 1.0, z]])
            .collect();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_indices(Indices::U32((0..12).collect()));

        sort_triangles(&mut mesh, Vec3::NEG_Z);

        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("the mesh keeps its indices");
        };
        let order: Vec<u32> = indices.iter().step_by(3).map(|first| first / 3).collect();
        assert_eq!(order, [1, 0, 2, 3]);
    }
}
