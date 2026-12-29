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
    /// triangles around the first vertex
    TriangleFan = 5,
    /// every four vertices are a face
    Quads = 6,
    /// every two vertices add a face to the two before
    QuadStrip = 7,
}

impl Topology {
    pub fn to_primitive_topology(self) -> PrimitiveTopology {
        match self {
            Self::PointList => PrimitiveTopology::PointList,
            Self::LineList => PrimitiveTopology::LineList,
            Self::LineStrip => PrimitiveTopology::LineStrip,
            Self::TriangleList => PrimitiveTopology::TriangleList,
            Self::TriangleStrip => PrimitiveTopology::TriangleStrip,
            // indexed as triangles when vertices are added
            Self::TriangleFan | Self::Quads | Self::QuadStrip => PrimitiveTopology::TriangleList,
        }
    }

    /// Whether its faces are made of indices, added as each face completes.
    fn indexed(self) -> bool {
        matches!(self, Self::TriangleFan | Self::Quads | Self::QuadStrip)
    }

    /// The triangles the vertex that makes `count` completes, as vertex indices.
    fn triangles_at(self, count: u32) -> Option<[u32; 6]> {
        let n = count;
        match self {
            Self::TriangleFan if n >= 3 => Some([0, n - 2, n - 1, 0, 0, 0]),
            Self::Quads if n >= 4 && n.is_multiple_of(4) => {
                Some([n - 4, n - 3, n - 2, n - 4, n - 2, n - 1])
            }
            Self::QuadStrip if n >= 4 && n.is_multiple_of(2) => {
                Some([n - 4, n - 3, n - 1, n - 4, n - 1, n - 2])
            }
            _ => None,
        }
    }

    fn edges(self) -> Edges {
        match self {
            Self::Quads | Self::QuadStrip => Edges::Quads,
            _ => Edges::Triangles,
        }
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::PointList),
            1 => Some(Self::LineList),
            2 => Some(Self::LineStrip),
            3 => Some(Self::TriangleList),
            4 => Some(Self::TriangleStrip),
            5 => Some(Self::TriangleFan),
            6 => Some(Self::Quads),
            7 => Some(Self::QuadStrip),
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
            _ if s.eq_ignore_ascii_case(consts::TRIANGLE_FAN) => Some(Self::TriangleFan),
            _ if s.eq_ignore_ascii_case(consts::QUADS) => Some(Self::Quads),
            _ if s.eq_ignore_ascii_case(consts::QUAD_STRIP) => Some(Self::QuadStrip),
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
    pub topology: Topology,
    /// the size it is scaled from, when not its own bounds: an SVG's page
    pub size: Option<Vec2>,
    /// strokes recorded with the geometry
    pub lines: Option<RecordedLines>,
    /// strokes stored as triangles
    pub strokes: Option<StrokeMesh>,
    /// the draw layers its meshes span
    pub layers: u32,
    /// fills and strokes its file left out, added once the colors are cleared
    pub unpainted: Option<Box<(Mesh, Mesh)>>,
}

/// On a graphics whose draws are being recorded into this geometry.
#[derive(Component)]
pub struct RecordingInto(pub Entity);

/// Strokes as triangles, drawn in their own colors until those are cleared, then in the stroke color.
#[derive(Clone)]
pub struct StrokeMesh {
    pub mesh: Handle<Mesh>,
    pub translucent: bool,
    pub colored: bool,
}

/// Stroke segments stored with a geometry: the opaque and the translucent ones.
#[derive(Clone, Default)]
pub struct RecordedLines {
    pub opaque: Option<Handle<Mesh>>,
    pub blended: Option<Handle<Mesh>>,
    /// weights are in world units instead of pixels
    pub perspective: bool,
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
            topology: Topology::default(),
            size: None,
            lines: None,
            strokes: None,
            layers: 1,
            unpainted: None,
        }
    }

    pub fn with_edges(mut self, edges: Edges) -> Self {
        self.edges = edges;
        self
    }

    pub fn with_topology(mut self, topology: Topology) -> Self {
        self.topology = topology;
        self.edges = topology.edges();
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
    if topology.indexed() {
        mesh.insert_indices(Indices::U32(Vec::new()));
    }

    let handle = meshes.add(mesh);
    commands
        .spawn(Geometry::new(handle, layout_entity).with_topology(topology))
        .id()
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
    if topology.indexed() {
        mesh.insert_indices(Indices::U32(Vec::new()));
    }

    let handle = meshes.add(mesh);
    Ok(commands
        .spawn(Geometry::new(handle, layout_entity).with_topology(topology))
        .id())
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

    let mut count = 0;
    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        positions.push(position.to_array());
        count = positions.len() as u32;
    }

    if let Some(triangles) = geometry.topology.triangles_at(count) {
        let used = match geometry.topology {
            Topology::TriangleFan => 3,
            _ => 6,
        };
        match mesh.indices_mut() {
            Some(Indices::U32(indices)) => indices.extend(&triangles[..used]),
            _ => mesh.insert_indices(Indices::U32(triangles[..used].to_vec())),
        }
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
    geometries: Query<(), With<Geometry>>,
) -> Result<()> {
    geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;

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

/// The size a geometry is scaled from: its page, or the bounds of its vertices.
pub fn size(
    In(entity): In<Entity>,
    geometries: Query<&Geometry>,
    meshes: Res<Assets<Mesh>>,
) -> Result<Vec2> {
    let geometry = geometries
        .get(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    if let Some(size) = geometry.size {
        return Ok(size);
    }
    let lines = geometry
        .lines
        .iter()
        .flat_map(|lines| [&lines.opaque, &lines.blended]);
    let handles = std::iter::once(&geometry.handle).chain(lines.flatten());
    let mut bounds: Option<(Vec2, Vec2)> = None;
    for handle in handles {
        let Some(VertexAttributeValues::Float32x3(positions)) = meshes
            .get(handle)
            .and_then(|mesh| mesh.attribute(Mesh::ATTRIBUTE_POSITION))
        else {
            continue;
        };
        for position in positions {
            let point = Vec2::new(position[0], position[1]);
            let (min, max) = bounds.unwrap_or((point, point));
            bounds = Some((min.min(point), max.max(point)));
        }
    }
    Ok(bounds.map_or(Vec2::ZERO, |(min, max)| max - min))
}

/// Makes every vertex white, so the fill alone colors the geometry.
pub fn clear_colors(
    In(entity): In<Entity>,
    mut geometries: Query<&mut Geometry>,
    mut meshes: ResMut<Assets<Mesh>>,
) -> Result<()> {
    let mut geometry = geometries
        .get_mut(entity)
        .map_err(|_| ProcessingError::GeometryNotFound)?;
    let mesh = meshes
        .get_mut(&geometry.handle)
        .map(|m| m.into_inner())
        .ok_or(ProcessingError::GeometryNotFound)?;
    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        colors.fill([1.0; 4]);
    }
    geometry.translucent = false;
    let unpainted = geometry.unpainted.take();
    if let Some(unpainted) = &unpainted
        && let Err(error) = mesh.merge(&unpainted.0)
    {
        debug!("unpainted fills not added: {error}");
    }
    if let Some(strokes) = &mut geometry.strokes {
        if let Some(mesh) = meshes.get_mut(&strokes.mesh).map(|m| m.into_inner()) {
            if let Some(VertexAttributeValues::Float32x4(colors)) =
                mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
            {
                colors.fill([1.0; 4]);
            }
            if let Some(unpainted) = &unpainted
                && let Err(error) = mesh.merge(&unpainted.1)
            {
                debug!("unpainted strokes not added: {error}");
            }
        }
        strokes.translucent = false;
        strokes.colored = false;
    } else if let Some(unpainted) = unpainted {
        geometry.strokes = Some(StrokeMesh {
            mesh: meshes.add(unpainted.1),
            translucent: false,
            colored: false,
        });
    }
    Ok(())
}

/// Sets each vertex normal from the triangles around it; vertices that share no triangle get flat faces.
pub fn compute_normals(
    In(entity): In<Entity>,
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
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return Ok(());
    };
    let indices: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|i| i as u32).collect(),
        None => (0..positions.len() as u32).collect(),
    };
    let triangles: Vec<[u32; 3]> = match mesh.primitive_topology() {
        PrimitiveTopology::TriangleList => indices.as_chunks::<3>().0.to_vec(),
        PrimitiveTopology::TriangleStrip => indices
            .windows(3)
            .enumerate()
            .map(|(i, w)| match i % 2 {
                0 => [w[0], w[1], w[2]],
                _ => [w[1], w[0], w[2]],
            })
            .collect(),
        _ => {
            return Err(ProcessingError::InvalidArgument(
                "only a geometry of triangles has normals to compute".to_string(),
            ));
        }
    };
    let normals = vertex_normals(positions, &triangles);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    Ok(())
}

/// Area-weighted normals: each triangle adds its cross product to its three vertices.
pub(crate) fn vertex_normals(positions: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut sums = vec![Vec3::ZERO; positions.len()];
    for triangle in triangles {
        let [a, b, c] = triangle.map(|i| positions.get(i as usize).copied().map(Vec3::from));
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            continue;
        };
        let face = (b - a).cross(c - a);
        for &i in triangle {
            sums[i as usize] += face;
        }
    }
    sums.into_iter()
        .map(|sum| sum.try_normalize().unwrap_or(Vec3::Z).to_array())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_destroyed_geometry_keeps_its_mesh_until_the_last_user_is_gone() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Mesh>();
        let used = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::default());
        let id = used.id();
        let world = app.world_mut();
        let layout = world.spawn_empty().id();
        let geometry = world.spawn(Geometry::new(used.clone(), layout)).id();
        let alive = |app: &App| app.world().resource::<Assets<Mesh>>().contains(id);

        app.world_mut()
            .run_system_cached_with(destroy, geometry)
            .unwrap()
            .unwrap();
        app.update();
        assert!(alive(&app));

        drop(used);
        app.update();
        app.update();
        assert!(!alive(&app));
    }

    #[test]
    fn quads_index_two_triangles_per_four_vertices() {
        assert_eq!(Topology::Quads.triangles_at(3), None);
        assert_eq!(Topology::Quads.triangles_at(4), Some([0, 1, 2, 0, 2, 3]));
        assert_eq!(Topology::Quads.triangles_at(6), None);
        assert_eq!(Topology::Quads.triangles_at(8), Some([4, 5, 6, 4, 6, 7]));
    }

    #[test]
    fn a_quad_strip_adds_a_face_every_two_vertices() {
        assert_eq!(
            Topology::QuadStrip.triangles_at(4),
            Some([0, 1, 3, 0, 3, 2])
        );
        assert_eq!(Topology::QuadStrip.triangles_at(5), None);
        assert_eq!(
            Topology::QuadStrip.triangles_at(6),
            Some([2, 3, 5, 2, 5, 4])
        );
    }

    #[test]
    fn a_fan_turns_around_its_first_vertex() {
        assert_eq!(Topology::TriangleFan.triangles_at(2), None);
        assert_eq!(
            Topology::TriangleFan
                .triangles_at(5)
                .map(|t| [t[0], t[1], t[2]]),
            Some([0, 3, 4])
        );
    }

    #[test]
    fn normals_follow_the_winding_and_blend_at_shared_vertices() {
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ];
        let flat = vertex_normals(&positions, &[[0, 1, 2]]);
        assert_eq!(flat[0], [0.0, 0.0, 1.0]);
        // unused vertex
        assert_eq!(flat[3], [0.0, 0.0, 1.0]);
        let shared = vertex_normals(&positions, &[[0, 1, 2], [0, 3, 1]]);
        let n = Vec3::from(shared[0]);
        assert!((n - Vec3::new(0.0, 1.0, 1.0).normalize()).length() < 1e-6);
    }
}
