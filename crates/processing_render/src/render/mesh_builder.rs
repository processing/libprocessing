use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use lyon::tessellation::{
    FillVertex, StrokeVertex, VertexId,
    geometry_builder::{
        FillGeometryBuilder, GeometryBuilder, GeometryBuilderError, StrokeGeometryBuilder,
    },
};

/// One vertex of a batch mesh; the color is linear.
#[derive(Debug, Clone, Copy)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

impl MeshVertex {
    /// A vertex in the z = 0 plane.
    fn flat(x: f32, y: f32, color: [f32; 4]) -> Self {
        Self {
            position: [x, y, 0.0],
            color,
            normal: [0.0, 0.0, 1.0],
            uv: [0.0, 0.0],
        }
    }
}

/// Where a tessellated vertex gets its data from.
enum Source<'a> {
    /// one color
    Color([f32; 4]),
    /// linear rgba from the path's first four attributes
    PathColors,
    /// built from the tessellated position and the path's interpolated attributes
    Mapped(&'a dyn Fn(lyon::math::Point, &[f32]) -> MeshVertex),
}

pub struct MeshBuilder<'a> {
    mesh: &'a mut Mesh,
    source: Source<'a>,
    /// where the mesh stood when the tessellation began, to undo a failed one
    begin_vertex_count: usize,
    begin_index_count: usize,
    reverse_winding: bool,
}

impl<'a> MeshBuilder<'a> {
    pub fn new(mesh: &'a mut Mesh, color: Color) -> Self {
        Self {
            mesh,
            source: Source::Color(color.to_linear().to_f32_array()),
            begin_vertex_count: 0,
            begin_index_count: 0,
            reverse_winding: false,
        }
    }

    /// Colors come from the path's attributes, interpolated across the shape.
    pub fn with_path_colors(mesh: &'a mut Mesh) -> Self {
        Self {
            mesh,
            source: Source::PathColors,
            begin_vertex_count: 0,
            begin_index_count: 0,
            reverse_winding: false,
        }
    }

    /// Every vertex is built by `map` from its position and interpolated attributes.
    pub fn with_vertex_map(
        mesh: &'a mut Mesh,
        map: &'a dyn Fn(lyon::math::Point, &[f32]) -> MeshVertex,
    ) -> Self {
        Self {
            mesh,
            source: Source::Mapped(map),
            begin_vertex_count: 0,
            begin_index_count: 0,
            reverse_winding: false,
        }
    }

    /// Emits each triangle wound the other way.
    pub fn reversed(mut self) -> Self {
        self.reverse_winding = true;
        self
    }

    fn vertex(&self, position: lyon::math::Point, attributes: &[f32]) -> MeshVertex {
        match (&self.source, attributes) {
            (Source::Color(color), _) => MeshVertex::flat(position.x, position.y, *color),
            (Source::PathColors, [r, g, b, a, ..]) => {
                MeshVertex::flat(position.x, position.y, [*r, *g, *b, *a])
            }
            (Source::PathColors, _) => MeshVertex::flat(position.x, position.y, [1.0; 4]),
            (Source::Mapped(map), attributes) => map(position, attributes),
        }
    }

    fn push_vertex(&mut self, vertex: MeshVertex) -> VertexId {
        let id = VertexId::from_usize(self.vertex_count());

        if let Some(VertexAttributeValues::Float32x3(positions)) =
            self.mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        {
            positions.push(vertex.position);
        }

        if let Some(VertexAttributeValues::Float32x4(colors)) =
            self.mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        {
            colors.push(vertex.color);
        }

        if let Some(VertexAttributeValues::Float32x3(normals)) =
            self.mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        {
            normals.push(vertex.normal);
        }

        if let Some(VertexAttributeValues::Float32x2(uvs)) =
            self.mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
        {
            uvs.push(vertex.uv);
        }

        id
    }

    fn push_index(&mut self, index: u32) {
        if let Some(Indices::U32(indices)) = self.mesh.indices_mut() {
            indices.push(index);
        }
    }

    fn vertex_count(&self) -> usize {
        if let Some(VertexAttributeValues::Float32x3(positions)) =
            self.mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        {
            positions.len()
        } else {
            0
        }
    }
}

impl<'a> GeometryBuilder for MeshBuilder<'a> {
    fn begin_geometry(&mut self) {
        self.begin_vertex_count = self.vertex_count();
        self.begin_index_count = match self.mesh.indices() {
            Some(indices) => indices.len(),
            None => 0,
        };
    }

    fn add_triangle(&mut self, a: VertexId, b: VertexId, c: VertexId) {
        let (b, c) = if self.reverse_winding { (c, b) } else { (b, c) };
        self.push_index(a.to_usize() as u32);
        self.push_index(b.to_usize() as u32);
        self.push_index(c.to_usize() as u32);
    }

    /// Drops what a failed tessellation added, leaving the rest of the batch intact.
    fn abort_geometry(&mut self) {
        let vertices = self.begin_vertex_count;
        for (_, values) in self.mesh.attributes_mut() {
            match values {
                VertexAttributeValues::Float32x2(values) => values.truncate(vertices),
                VertexAttributeValues::Float32x3(values) => values.truncate(vertices),
                VertexAttributeValues::Float32x4(values) => values.truncate(vertices),
                _ => {}
            }
        }
        if let Some(Indices::U32(indices)) = self.mesh.indices_mut() {
            indices.truncate(self.begin_index_count);
        }
    }
}

impl<'a> FillGeometryBuilder for MeshBuilder<'a> {
    fn add_fill_vertex(
        &mut self,
        mut vertex: FillVertex,
    ) -> Result<VertexId, GeometryBuilderError> {
        let position = vertex.position();
        let vertex = self.vertex(position, vertex.interpolated_attributes());
        Ok(self.push_vertex(vertex))
    }
}

impl<'a> StrokeGeometryBuilder for MeshBuilder<'a> {
    fn add_stroke_vertex(
        &mut self,
        mut vertex: StrokeVertex,
    ) -> Result<VertexId, GeometryBuilderError> {
        let position = vertex.position();
        let vertex = self.vertex(position, vertex.interpolated_attributes());
        Ok(self.push_vertex(vertex))
    }
}
