//! Geometry is a retained-mode representation of 3D mesh data that can be used for efficient
//! rendering. Typically, Processing's "sketch" API creates new mesh data every frame, which can be
//! inefficient for complex geometries. Geometry is backed by a Bevy [`Mesh`](Mesh) asset.
pub(crate) mod attribute;
pub mod layout;

pub use attribute::*;
pub use layout::{VertexLayout, hash_attr_name};

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, MeshVertexAttributeId, VertexAttributeValues},
    prelude::*,
    render::render_resource::PrimitiveTopology,
};

use crate::render::primitive::{box_mesh, grid_mesh, sphere_mesh};
use processing_core::error::{ProcessingError, Result};

pub struct GeometryPlugin;

impl Plugin for GeometryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuiltinAttributes>();
        app.init_resource::<attribute::AttributeRegistry>();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Topology {
    PointList = 0,
    LineList = 1,
    LineStrip = 2,
    #[default]
    TriangleList = 3,
    TriangleStrip = 4,
}

impl Topology {
    pub fn to_primitive_topology(self) -> PrimitiveTopology {
        match self {
            Self::PointList => PrimitiveTopology::PointList,
            Self::LineList => PrimitiveTopology::LineList,
            Self::LineStrip => PrimitiveTopology::LineStrip,
            Self::TriangleList => PrimitiveTopology::TriangleList,
            Self::TriangleStrip => PrimitiveTopology::TriangleStrip,
        }
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::PointList),
            1 => Some(Self::LineList),
            2 => Some(Self::LineStrip),
            3 => Some(Self::TriangleList),
            4 => Some(Self::TriangleStrip),
            _ => None,
        }
    }

    /// Accepts the shape names (`triangles`, `lines`, ...), not the variant names.
    pub fn parse(s: &str) -> Option<Self> {
        use processing_core::constants as consts;
        match () {
            _ if s.eq_ignore_ascii_case(consts::POINTS) => Some(Self::PointList),
            _ if s.eq_ignore_ascii_case(consts::LINES) => Some(Self::LineList),
            _ if s.eq_ignore_ascii_case(consts::LINE_STRIP) => Some(Self::LineStrip),
            _ if s.eq_ignore_ascii_case(consts::TRIANGLES) => Some(Self::TriangleList),
            _ if s.eq_ignore_ascii_case(consts::TRIANGLE_STRIP) => Some(Self::TriangleStrip),
            _ => None,
        }
    }
}

/// Which edges of a triangle mesh the stroke draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Edges {
    #[default]
    Triangles,
    /// built-in primitives, whose triangle pairs are faces
    Quads,
    /// an imported model, which is never stroked
    None,
}

#[derive(Component)]
pub struct Geometry {
    pub(crate) handle: Handle<Mesh>,
    pub layout: Entity,
    pub current_normal: [f32; 3],
    pub current_color: [f32; 4],
    pub current_uv: [f32; 2],
    pub custom_current: HashMap<MeshVertexAttributeId, AttributeValue>,
    /// set once a color with alpha below one is used; never cleared
    pub translucent: bool,
    pub edges: Edges,
}

impl Geometry {
    pub fn new(handle: Handle<Mesh>, layout: Entity) -> Self {
        Self {
            handle,
            layout,
            current_normal: [0.0, 0.0, 1.0],
            current_color: [1.0, 1.0, 1.0, 1.0],
            current_uv: [0.0, 0.0],
            custom_current: HashMap::new(),
            translucent: false,
            edges: Edges::default(),
        }
    }

    pub fn with_edges(mut self, edges: Edges) -> Self {
        self.edges = edges;
        self
    }
}

pub fn create(
    In(topology): In<Topology>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    builtins: Res<BuiltinAttributes>,
) -> Entity {
    let layout_entity = commands
        .spawn(VertexLayout::with_attributes(vec![
            builtins.position,
            builtins.normal,
            builtins.color,
            builtins.uv,
        ]))
        .id();

    let mut mesh = Mesh::new(
        topology.to_primitive_topology(),
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, Vec::<[f32; 4]>::new());
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new());

    let handle = meshes.add(mesh);
    commands.spawn(Geometry::new(handle, layout_entity)).id()
}

pub fn create_with_layout(
    In((layout_entity, topology)): In<(Entity, Topology)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    layouts: Query<&VertexLayout>,
    attrs: Query<&Attribute>,
) -> Result<Entity> {
    let layout = layouts
        .get(layout_entity)
        .map_err(|_| ProcessingError::LayoutNotFound)?;
    let mut mesh = Mesh::new(
        topology.to_primitive_topology(),
        RenderAssetUsages::default(),
    );

    for &attr_entity in layout.attributes() {
        let attr = attrs
            .get(attr_entity)
            .map_err(|_| ProcessingError::InvalidEntity)?;
        let empty_values = match attr.inner.format {
            bevy::render::render_resource::VertexFormat::Float32 => {
                VertexAttributeValues::Float32(Vec::new())
            }
            bevy::render::render_resource::VertexFormat::Float32x2 => {
                VertexAttributeValues::Float32x2(Vec::new())
            }
            bevy::render::render_resource::VertexFormat::Float32x3 => {
                VertexAttributeValues::Float32x3(Vec::new())
            }
            bevy::render::render_resource::VertexFormat::Float32x4 => {
                VertexAttributeValues::Float32x4(Vec::new())
            }
            _ => continue,
        };
        mesh.insert_attribute(attr.inner, empty_values);
    }

    let handle = meshes.add(mesh);
    Ok(commands.spawn(Geometry::new(handle, layout_entity)).id())
}

pub fn create_box(
    In((width, height, depth)): In<(f32, f32, f32)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    builtins: Res<BuiltinAttributes>,
) -> Entity {
    let handle = meshes.add(box_mesh(width, height, depth));

    let layout_entity = commands
        .spawn(VertexLayout::with_attributes(vec![
            builtins.position,
            builtins.normal,
            builtins.color,
            builtins.uv,
        ]))
        .id();

    commands
        .spawn(Geometry::new(handle, layout_entity).with_edges(Edges::Quads))
        .id()
}

pub fn create_sphere(
    In((radius, sectors, stacks)): In<(f32, u32, u32)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    builtins: Res<BuiltinAttributes>,
) -> Entity {
    let handle = meshes.add(sphere_mesh(radius, sectors, stacks));

    let layout_entity = commands
        .spawn(VertexLayout::with_attributes(vec![
            builtins.position,
            builtins.normal,
            builtins.color,
            builtins.uv,
        ]))
        .id();

    commands
        .spawn(Geometry::new(handle, layout_entity).with_edges(Edges::Quads))
        .id()
}

pub fn create_grid(
    In((nx, ny, nz, spacing)): In<(u32, u32, u32, f32)>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    builtins: Res<BuiltinAttributes>,
) -> Entity {
    let handle = meshes.add(grid_mesh(nx, ny, nz, spacing));

    let layout_entity = commands
        .spawn(VertexLayout::with_attributes(vec![
            builtins.position,
            builtins.color,
            builtins.uv,
        ]))
        .id();

    commands.spawn(Geometry::new(handle, layout_entity)).id()
}

pub fn create_from_mesh(
    In(mesh): In<Mesh>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    builtins: Res<BuiltinAttributes>,
) -> Entity {
    let handle = meshes.add(mesh);

    let layout_entity = commands
        .spawn(VertexLayout::with_attributes(vec![
            builtins.position,
            builtins.normal,
            builtins.color,
            builtins.uv,
        ]))
        .id();

    commands.spawn(Geometry::new(handle, layout_entity)).id()
}

pub fn normal(world: &mut World, entity: Entity, normal: Vec3) -> Result<()> {
    let mut geometry = world
        .get_mut::<Geometry>(entity)
        .ok_or(ProcessingError::GeometryNotFound)?;
    geometry.current_normal = normal.to_array();
    Ok(())
}

pub fn color(world: &mut World, entity: Entity, color: Color) -> Result<()> {
    let mut geometry = world
        .get_mut::<Geometry>(entity)
        .ok_or(ProcessingError::GeometryNotFound)?;
    geometry.current_color = color.to_linear().to_f32_array();
    if color.alpha() < 1.0 {
        geometry.translucent = true;
    }
    Ok(())
}

pub fn uv(world: &mut World, entity: Entity, u: f32, v: f32) -> Result<()> {
    let mut geometry = world
        .get_mut::<Geometry>(entity)
        .ok_or(ProcessingError::GeometryNotFound)?;
    geometry.current_uv = [u, v];
    Ok(())
}

pub fn attribute(
    world: &mut World,
    geo_entity: Entity,
    attr_entity: Entity,
    value: AttributeValue,
) -> Result<()> {
    let attr = world
        .get::<Attribute>(attr_entity)
        .ok_or(ProcessingError::InvalidEntity)?;
    let attr_id = attr.inner.id;
    let mut geometry = world
        .get_mut::<Geometry>(geo_entity)
        .ok_or(ProcessingError::GeometryNotFound)?;
    geometry.custom_current.insert(attr_id, value);
    Ok(())
}

pub fn vertex(
    In((entity, position)): In<(Entity, Vec3)>,
    geometries: Query<&Geometry>,
    layouts: Query<&VertexLayout>,
    attrs: Query<&Attribute>,
    builtins: Res<BuiltinAttributes>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<()> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;

    let layout = layouts
        .get(geometry.layout)
        .map_err(|_| ProcessingError::LayoutNotFound)?;

    let mesh = meshes
        .get_mut(&geometry.handle)
        .map(|m| m.into_inner())
        .ok_or(ProcessingError::GeometryNotFound)?;

    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        positions.push(position.to_array());
    }

    if layout.has_attribute(builtins.normal)
        && let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        normals.push(geometry.current_normal);
    }

    if layout.has_attribute(builtins.color)
        && let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        colors.push(geometry.current_color);
    }

    if layout.has_attribute(builtins.uv)
        && let Some(VertexAttributeValues::Float32x2(uvs)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0)
    {
        uvs.push(geometry.current_uv);
    }

    for &attr_entity in layout.attributes() {
        if attr_entity == builtins.position
            || attr_entity == builtins.normal
            || attr_entity == builtins.color
            || attr_entity == builtins.uv
        {
            continue;
        }
        let attr = attrs
            .get(attr_entity)
            .map_err(|_| ProcessingError::InvalidEntity)?;
        if let Some(current) = geometry.custom_current.get(&attr.inner.id) {
            match (mesh.attribute_mut(attr.inner), current) {
                (Some(VertexAttributeValues::Float32(values)), AttributeValue::Float(v)) => {
                    values.push(*v);
                }
                (Some(VertexAttributeValues::Float32x2(values)), AttributeValue::Float2(v)) => {
                    values.push(*v);
                }
                (Some(VertexAttributeValues::Float32x3(values)), AttributeValue::Float3(v)) => {
                    values.push(*v);
                }
                (Some(VertexAttributeValues::Float32x4(values)), AttributeValue::Float4(v)) => {
                    values.push(*v);
                }
                _ => {}
            }
        }
    }

    Ok(())
}

pub fn index(
    In((entity, i)): In<(Entity, u32)>,
    geometries: Query<&Geometry>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<()> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;

    let mesh = meshes
        .get_mut(&geometry.handle)
        .map(|m| m.into_inner())
        .ok_or(ProcessingError::GeometryNotFound)?;

    match mesh.indices_mut() {
        Some(Indices::U32(indices)) => {
            indices.push(i);
        }
        Some(Indices::U16(indices)) => {
            indices.push(i as u16);
        }
        None => {
            mesh.insert_indices(Indices::U32(vec![i]));
        }
    }

    Ok(())
}

pub fn vertex_count(
    In(entity): In<Entity>,
    geometries: Query<&Geometry>,
    meshes: Res<Assets<Mesh>>,
) -> Result<u32> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    let mesh = meshes
        .get(&geometry.handle)
        .ok_or(ProcessingError::GeometryNotFound)?;
    Ok(mesh.count_vertices() as u32)
}

pub fn index_count(
    In(entity): In<Entity>,
    geometries: Query<&Geometry>,
    meshes: Res<Assets<Mesh>>,
) -> Result<u32> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    let mesh = meshes
        .get(&geometry.handle)
        .ok_or(ProcessingError::GeometryNotFound)?;
    Ok(mesh.indices().map(|i| i.len() as u32).unwrap_or(0))
}

pub fn destroy(
    In(entity): In<Entity>,
    mut commands: Commands,
    geometries: Query<&Geometry>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<()> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;

    meshes.remove(&geometry.handle);
    commands.entity(entity).despawn();
    Ok(())
}

/// Reflects a y-up mesh into the y-down world: positions, normals, tangents and winding
pub(crate) fn mirror_y(mesh: &mut Mesh) {
    for attr in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_NORMAL] {
        if let Some(VertexAttributeValues::Float32x3(v)) = mesh.attribute_mut(attr) {
            for p in v.iter_mut() {
                p[1] = -p[1];
            }
        }
    }
    // the bitangent is `cross(normal, tangent) * w`, and a mirror flips that handedness
    if let Some(VertexAttributeValues::Float32x4(v)) = mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT) {
        for t in v.iter_mut() {
            t[1] = -t[1];
            t[3] = -t[3];
        }
    }
    // a reflection reverses winding; `invert_winding` skips unindexed meshes, so index them first
    if mesh.indices().is_none() && mesh.primitive_topology() == PrimitiveTopology::TriangleList {
        let n = mesh.count_vertices() as u32;
        mesh.insert_indices(Indices::U32((0..n).collect()));
    }
    let _ = mesh.invert_winding();
}
