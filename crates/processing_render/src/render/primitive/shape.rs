use bevy::{
    mesh::{Indices, VertexAttributeValues},
    prelude::*,
};
use lyon::{geom::Point, path::Path};

use crate::render::command::ShapeKind;
use crate::render::line::{LineEnd, LineMesh};
use crate::render::mesh_builder::MeshVertex;
use crate::render::primitive::{
    StrokeConfig, StrokeWeight, TessellationMode, tessellate_colored_stroke, tessellate_mapped_fill,
};

#[derive(Debug, Clone)]
pub enum VertexType {
    Normal(Vec3),
    CubicBezier { c1: Vec3, c2: Vec3, to: Vec3 },
    QuadraticBezier { c: Vec3, to: Vec3 },
    CurveVertex(Vec3),
}

impl VertexType {
    /// Every point of the vertex, control points included.
    fn points(&self) -> impl Iterator<Item = Vec3> {
        let points = match *self {
            VertexType::Normal(to) | VertexType::CurveVertex(to) => [None, None, Some(to)],
            VertexType::QuadraticBezier { c, to } => [None, Some(c), Some(to)],
            VertexType::CubicBezier { c1, c2, to } => [Some(c1), Some(c2), Some(to)],
        };
        points.into_iter().flatten()
    }
}

/// What was current when a vertex was added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VertexStyle {
    /// the tint when textured; transparent with no fill
    pub fill: Color,
    /// transparent when the vertex was added with no stroke
    pub stroke: Color,
    pub weight: f32,
    /// `None` takes the normal of the face
    pub normal: Option<Vec3>,
    /// normalized; `None` takes the shape kind's default
    pub uv: Option<Vec2>,
}

/// A zero-width stroke tessellates to NaN vertices.
const MIN_VERTEX_WEIGHT: f32 = 1e-3;

impl VertexStyle {
    fn fill_color(&self) -> [f32; 4] {
        self.fill.to_linear().to_f32_array()
    }

    /// Color, then the weight the tessellator scales the line by.
    fn stroke_attributes(&self) -> [f32; 5] {
        let [r, g, b, a] = self.stroke.to_linear().to_f32_array();
        [r, g, b, a, self.weight.max(MIN_VERTEX_WEIGHT)]
    }

    /// The style a fraction `t` of the way to `other`.
    fn mix(&self, other: &VertexStyle, t: f32) -> VertexStyle {
        let color = |a: Color, b: Color| Color::from(a.to_linear().mix(&b.to_linear(), t));
        VertexStyle {
            fill: color(self.fill, other.fill),
            stroke: color(self.stroke, other.stroke),
            weight: self.weight + (other.weight - self.weight) * t,
            normal: match (self.normal, other.normal) {
                (Some(a), Some(b)) => Some(a.lerp(b, t).normalize_or(a)),
                (normal, _) => normal,
            },
            // a missing texture coordinate counts as (0, 0)
            uv: match (self.uv, other.uv) {
                (None, None) => None,
                (a, b) => Some(a.unwrap_or(Vec2::ZERO).lerp(b.unwrap_or(Vec2::ZERO), t)),
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct Contour {
    pub vertices: Vec<VertexType>,
    /// one per vertex
    pub styles: Vec<VertexStyle>,
}

#[derive(Debug, Clone)]
pub struct ShapeBuilder {
    pub kind: ShapeKind,
    pub contours: Vec<Contour>,
    pub in_contour: bool,
    /// how tightly curve vertices fit their points
    pub curve_tightness: f32,
}

impl ShapeBuilder {
    pub fn new(kind: ShapeKind, curve_tightness: f32) -> Self {
        Self {
            kind,
            curve_tightness,
            contours: vec![Contour {
                vertices: Vec::new(),
                styles: Vec::new(),
            }],
            in_contour: false,
        }
    }

    pub fn push_vertex(&mut self, vt: VertexType, style: VertexStyle) {
        let contour = if self.in_contour {
            self.contours.last_mut().unwrap()
        } else {
            &mut self.contours[0]
        };
        contour.vertices.push(vt);
        contour.styles.push(style);
    }

    pub fn begin_contour(&mut self) {
        self.in_contour = true;
        self.contours.push(Contour {
            vertices: Vec::new(),
            styles: Vec::new(),
        });
    }

    pub fn end_contour(&mut self) {
        self.in_contour = false;
    }

    fn points(&self) -> impl Iterator<Item = Vec3> {
        self.contours
            .iter()
            .flat_map(|contour| contour.vertices.iter().flat_map(VertexType::points))
    }

    /// Whether every point, control points included, lies in the z = 0 plane.
    pub fn is_flat(&self) -> bool {
        self.points().all(|point| point.z == 0.0)
    }

    fn is_finite(&self) -> bool {
        self.points().all(Vec3::is_finite)
    }

    fn styles(&self) -> impl Iterator<Item = &VertexStyle> {
        self.contours.iter().flat_map(|contour| &contour.styles)
    }

    pub fn fill_colors(&self) -> Vec<Color> {
        self.styles().map(|style| style.fill).collect()
    }

    pub fn stroke_colors(&self) -> Vec<Color> {
        self.styles().map(|style| style.stroke).collect()
    }
}

/// The plane a polygon is tessellated in.
struct Plane {
    origin: Vec3,
    u: Vec3,
    v: Vec3,
    normal: Vec3,
}

impl Plane {
    /// The plane 2D shapes are drawn in.
    const XY: Plane = Plane {
        origin: Vec3::ZERO,
        u: Vec3::X,
        v: Vec3::Y,
        normal: Vec3::Z,
    };

    fn of(builder: &ShapeBuilder) -> Plane {
        if builder.is_flat() {
            return Plane::XY;
        }

        // Newell's method: the normal of the plane that best fits the drawn outline
        let outline: Vec<Vec3> =
            flatten_contour(&builder.contours[0], builder.curve_tightness, 1.0)
                .into_iter()
                .map(|(point, _)| point)
                .collect();
        let mut normal = Vec3::ZERO;
        for (i, a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            normal += Vec3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
        }
        let Some(normal) = normal.try_normalize() else {
            return Plane::XY;
        };
        // the same plane whichever way the outline winds
        let leading = [normal.z, normal.y, normal.x]
            .into_iter()
            .find(|component| *component != 0.0)
            .unwrap_or(1.0);
        let normal = if leading < 0.0 { -normal } else { normal };
        let (u, v) = normal.any_orthonormal_pair();
        Plane {
            origin: outline.first().copied().unwrap_or(Vec3::ZERO),
            u,
            v,
            normal,
        }
    }

    fn is_xy(&self) -> bool {
        self.origin == Vec3::ZERO && self.u == Vec3::X && self.v == Vec3::Y
    }

    /// The point in the plane's coordinates, and its height off the plane.
    fn project(&self, point: Vec3) -> (Point<f32>, f32) {
        let offset = point - self.origin;
        (
            Point::new(offset.dot(self.u), offset.dot(self.v)),
            offset.dot(self.normal),
        )
    }

    fn lift(&self, point: Point<f32>, height: f32) -> Vec3 {
        self.origin + self.u * point.x + self.v * point.y + self.normal * height
    }
}

/// The weight shared by all the styles, or per-vertex weights when they differ.
fn stroke_weight<'a>(styles: impl IntoIterator<Item = &'a VertexStyle>) -> StrokeWeight {
    let mut styles = styles.into_iter();
    let Some(first) = styles.next() else {
        return StrokeWeight::Constant(0.0);
    };
    if styles.all(|style| style.weight == first.weight) {
        StrokeWeight::Constant(first.weight)
    } else {
        StrokeWeight::PerVertex
    }
}

/// Whether a stroke of this weight draws anything.
fn is_visible(weight: StrokeWeight) -> bool {
    !matches!(weight, StrokeWeight::Constant(w) if w <= 0.0 || w.is_nan())
}

/// Fills a shape of any kind with per-vertex styles.
pub fn build_shape_fill(
    mesh: &mut Mesh,
    builder: &ShapeBuilder,
    close: bool,
    in_space: bool,
    matrix_scale: f32,
) {
    if !builder.is_finite() {
        return;
    }
    if builder.kind != ShapeKind::Polygon {
        for primitive in shape_primitives(builder) {
            push_primitive(mesh, &primitive, in_space);
        }
        return;
    }

    let plane = Plane::of(builder);
    // off the xy plane, curves are flattened before tessellating
    let flattened;
    let builder = if plane.is_xy() {
        builder
    } else {
        flattened = ShapeBuilder {
            kind: builder.kind,
            in_contour: false,
            curve_tightness: builder.curve_tightness,
            contours: builder
                .contours
                .iter()
                .map(|contour| {
                    let (vertices, styles) =
                        flatten_contour(contour, builder.curve_tightness, matrix_scale)
                            .into_iter()
                            .map(|(point, style)| (VertexType::Normal(point), style))
                            .unzip();
                    Contour { vertices, styles }
                })
                .collect(),
        };
        &flattened
    };
    // color, height off the plane, texture coordinate, normal
    let path = build_polygon_path(builder, close, &plane, |style, height| {
        let [r, g, b, a] = style.fill_color();
        let uv = style.uv.unwrap_or(Vec2::ZERO);
        let normal = style.normal.unwrap_or(plane.normal);
        vec![r, g, b, a, height, uv.x, uv.y, normal.x, normal.y, normal.z]
    });
    tessellate_mapped_fill(mesh, &path, &|point, attributes| match *attributes {
        [r, g, b, a, height, u, v, nx, ny, nz] => MeshVertex {
            position: plane.lift(point, height).to_array(),
            color: [r, g, b, a],
            normal: Vec3::new(nx, ny, nz).normalize_or(plane.normal).to_array(),
            uv: [u, v],
        },
        _ => MeshVertex {
            position: plane.lift(point, 0.0).to_array(),
            color: [1.0; 4],
            normal: plane.normal.to_array(),
            uv: [0.0, 0.0],
        },
    });
}

/// Strokes a 2D shape of any kind as ribbons in its plane.
pub fn build_shape_stroke(
    mesh: &mut Mesh,
    builder: &ShapeBuilder,
    close: bool,
    stroke_config: &StrokeConfig,
) {
    if !builder.is_finite() {
        return;
    }
    if builder.kind == ShapeKind::Polygon {
        let weight = stroke_weight(builder.styles());
        if is_visible(weight) {
            let path = build_polygon_path(builder, close, &Plane::XY, |style, _| {
                style.stroke_attributes().to_vec()
            });
            tessellate_colored_stroke(mesh, &path, weight, stroke_config);
        }
        return;
    }
    for primitive in shape_primitives(builder) {
        let styles = &primitive.styles[..primitive.len];
        let weight = stroke_weight(styles);
        if !is_visible(weight) {
            continue;
        }
        if let [point] = *primitive.points() {
            // a point is a dot as wide as its stroke
            let style = styles[0];
            super::ellipse(
                mesh,
                point.x,
                point.y,
                style.weight,
                style.weight,
                style.stroke,
                TessellationMode::Fill,
                stroke_config,
            );
            continue;
        }
        let mut pb = Path::builder_with_attributes(5);
        for (i, (point, style)) in primitive.points().iter().zip(styles).enumerate() {
            let attributes = style.stroke_attributes();
            if i == 0 {
                pb.begin(Point::new(point.x, point.y), &attributes);
            } else {
                pb.line_to(Point::new(point.x, point.y), &attributes);
            }
        }
        pb.end(primitive.len > 2);
        tessellate_colored_stroke(mesh, &pb.build(), weight, stroke_config);
    }
}

/// The most segments a curve is flattened into.
const MAX_CURVE_STEPS: usize = 24;
/// About how long each segment is on screen.
const CURVE_STEP_PIXELS: f32 = 4.0;

/// How many segments a curve gets, from the length of its control polygon on screen.
fn curve_steps(control_polygon: &[Vec3], matrix_scale: f32) -> usize {
    let length: f32 = control_polygon
        .windows(2)
        .map(|pair| pair[0].distance(pair[1]))
        .sum();
    let steps = (length * matrix_scale / CURVE_STEP_PIXELS).ceil();
    // a NaN or tiny length still gets one segment
    (steps as usize).clamp(1, MAX_CURVE_STEPS)
}

/// Appends a shape's stroke as camera-facing segments.
pub fn build_shape_lines(
    lines: &mut LineMesh,
    builder: &ShapeBuilder,
    close: bool,
    matrix_scale: f32,
) {
    if !builder.is_finite() {
        return;
    }
    let end = |position: Vec3, style: &VertexStyle| LineEnd {
        position,
        color: style.stroke,
        weight: style.weight,
    };

    if builder.kind != ShapeKind::Polygon {
        for primitive in shape_primitives(builder) {
            let ends: Vec<LineEnd> = primitive
                .points()
                .iter()
                .zip(&primitive.styles)
                .map(|(point, style)| end(*point, style))
                .collect();
            match ends.as_slice() {
                [point] => lines.point(*point),
                [start, finish] => lines.segment(*start, *finish),
                ends => {
                    for i in 0..ends.len() {
                        lines.segment(ends[i], ends[(i + 1) % ends.len()]);
                    }
                }
            }
        }
        return;
    }

    for (contour_idx, contour) in builder.contours.iter().enumerate() {
        let ends: Vec<LineEnd> = flatten_contour(contour, builder.curve_tightness, matrix_scale)
            .iter()
            .map(|(position, style)| end(*position, style))
            .collect();
        for pair in ends.windows(2) {
            lines.segment(pair[0], pair[1]);
        }
        if (close || contour_idx > 0) && ends.len() > 2 {
            lines.segment(ends[ends.len() - 1], ends[0]);
        }
    }
}

/// A contour with its curves flattened and styles interpolated.
fn flatten_contour(
    contour: &Contour,
    tightness: f32,
    matrix_scale: f32,
) -> Vec<(Vec3, VertexStyle)> {
    let mut flat: Vec<(Vec3, VertexStyle)> = Vec::new();
    for (vertex, style) in expand_curve_vertices(&contour.vertices, &contour.styles, tightness) {
        let to = vertex.points().last().unwrap_or(Vec3::ZERO);
        match (vertex, flat.last().copied()) {
            (VertexType::CubicBezier { c1, c2, .. }, Some((from, from_style))) => {
                let steps = curve_steps(&[from, c1, c2, to], matrix_scale);
                for step in 1..=steps {
                    let t = step as f32 / steps as f32;
                    let u = 1.0 - t;
                    let position = from * (u * u * u)
                        + c1 * (3.0 * u * u * t)
                        + c2 * (3.0 * u * t * t)
                        + to * (t * t * t);
                    flat.push((position, from_style.mix(&style, t)));
                }
            }
            (VertexType::QuadraticBezier { c, .. }, Some((from, from_style))) => {
                let steps = curve_steps(&[from, c, to], matrix_scale);
                for step in 1..=steps {
                    let t = step as f32 / steps as f32;
                    let u = 1.0 - t;
                    let position = from * (u * u) + c * (2.0 * u * t) + to * (t * t);
                    flat.push((position, from_style.mix(&style, t)));
                }
            }
            // a curve with nothing before it has no start
            (VertexType::CubicBezier { .. } | VertexType::QuadraticBezier { .. }, None) => {}
            _ => flat.push((to, style)),
        }
    }
    flat
}

/// The outline of a polygon shape in `plane`.
fn build_polygon_path(
    builder: &ShapeBuilder,
    close: bool,
    plane: &Plane,
    attributes: impl Fn(&VertexStyle, f32) -> Vec<f32>,
) -> Path {
    let num_attributes = builder
        .styles()
        .next()
        .map_or(0, |style| attributes(style, 0.0).len());
    let mut pb = Path::builder_with_attributes(num_attributes);

    for (contour_idx, contour) in builder.contours.iter().enumerate() {
        if contour.vertices.is_empty() {
            continue;
        }

        // collect curve vertices and convert to bezier segments
        let expanded =
            expand_curve_vertices(&contour.vertices, &contour.styles, builder.curve_tightness);

        let mut started = false;

        for (vt, style) in &expanded {
            match *vt {
                VertexType::Normal(to) => {
                    let (to, height) = plane.project(to);
                    let attributes = attributes(style, height);
                    if !started {
                        pb.begin(to, &attributes);
                        started = true;
                    } else {
                        pb.line_to(to, &attributes);
                    }
                }
                VertexType::CubicBezier { c1, c2, to } => {
                    if started {
                        let (to, height) = plane.project(to);
                        pb.cubic_bezier_to(
                            plane.project(c1).0,
                            plane.project(c2).0,
                            to,
                            &attributes(style, height),
                        );
                    }
                }
                VertexType::QuadraticBezier { c, to } => {
                    if started {
                        let (to, height) = plane.project(to);
                        pb.quadratic_bezier_to(plane.project(c).0, to, &attributes(style, height));
                    }
                }
                VertexType::CurveVertex(..) => {
                    // should have been expanded away
                }
            }
        }

        if started {
            // contours (holes) always close; outer shape closes if requested
            pb.end(close || contour_idx > 0);
        }
    }

    pb.build()
}

/// Expands curve vertices into cubic beziers (Catmull-Rom); every vertex keeps its style.
fn expand_curve_vertices(
    vertices: &[VertexType],
    styles: &[VertexStyle],
    tightness: f32,
) -> Vec<(VertexType, VertexStyle)> {
    let mut result = Vec::new();
    let mut curve_points: Vec<(Vec3, VertexStyle)> = Vec::new();

    for (vt, style) in vertices.iter().zip(styles) {
        match vt {
            VertexType::CurveVertex(point) => {
                curve_points.push((*point, *style));
            }
            _ => {
                if !curve_points.is_empty() {
                    flush_curve_points(&curve_points, tightness, &mut result);
                    curve_points.clear();
                }
                result.push((vt.clone(), *style));
            }
        }
    }

    if !curve_points.is_empty() {
        flush_curve_points(&curve_points, tightness, &mut result);
    }

    result
}

// convert a sequence of Catmull-Rom curve points into bezier segments.
fn flush_curve_points(
    points: &[(Vec3, VertexStyle)],
    tightness: f32,
    result: &mut Vec<(VertexType, VertexStyle)>,
) {
    if points.len() < 4 {
        // not enough for a curve segment, emit as normal vertices
        for &(point, style) in &points[1..points.len().saturating_sub(1).max(1)] {
            result.push((VertexType::Normal(point), style));
        }
        return;
    }

    // first drawn point is points[1]
    result.push((VertexType::Normal(points[1].0), points[1].1));

    let handle = super::curves::curve_handle(tightness);
    for i in 0..points.len() - 3 {
        let p0 = points[i].0;
        let p1 = points[i + 1].0;
        let (p2, style) = points[i + 2];
        let p3 = points[i + 3].0;

        // catmull-Rom to cubic bezier conversion
        // see https://en.wikipedia.org/wiki/Catmull%E2%80%93Rom_spline#Converting_to_B%C3%A9zier_curve
        result.push((
            VertexType::CubicBezier {
                c1: p1 + (p2 - p0) * handle,
                c2: p2 - (p3 - p1) * handle,
                to: p2,
            },
            style,
        ));
    }
}

/// One point, line, triangle or quad of a non-polygon shape, with the style of each vertex.
#[derive(Debug, Clone, Copy)]
struct ShapePrimitive {
    points: [Vec3; 4],
    styles: [VertexStyle; 4],
    len: usize,
}

impl ShapePrimitive {
    fn new(vertices: &[(Vec3, VertexStyle)]) -> Self {
        let mut points = [Vec3::ZERO; 4];
        let mut styles = [vertices[0].1; 4];
        for (i, (point, style)) in vertices.iter().enumerate() {
            points[i] = *point;
            styles[i] = *style;
        }
        Self {
            points,
            styles,
            len: vertices.len(),
        }
    }

    fn points(&self) -> &[Vec3] {
        &self.points[..self.len]
    }

    /// The face normal: from the winding for a shape in space, +z for a flat 2D shape.
    fn normal(&self, in_space: bool) -> Vec3 {
        let points = self.points();
        if !in_space || points.len() < 3 {
            return Vec3::Z;
        }
        (points[1] - points[0])
            .cross(points[2] - points[0])
            .normalize_or(Vec3::Z)
    }
}

/// Splits a non-polygon shape into its primitives.
fn shape_primitives(builder: &ShapeBuilder) -> Vec<ShapePrimitive> {
    let contour = &builder.contours[0];
    let v: Vec<(Vec3, VertexStyle)> = contour
        .vertices
        .iter()
        .zip(&contour.styles)
        .filter_map(|(vertex, style)| match vertex {
            VertexType::Normal(point) => Some((*point, *style)),
            _ => None,
        })
        .collect();

    let mut primitives = Vec::new();
    match builder.kind {
        ShapeKind::Points => {
            for vertex in &v {
                primitives.push(ShapePrimitive::new(&[*vertex]));
            }
        }
        ShapeKind::Lines => {
            for i in (1..v.len()).step_by(2) {
                primitives.push(ShapePrimitive::new(&[v[i - 1], v[i]]));
            }
        }
        ShapeKind::Triangles => {
            for i in (2..v.len()).step_by(3) {
                primitives.push(ShapePrimitive::new(&[v[i - 2], v[i - 1], v[i]]));
            }
        }
        ShapeKind::TriangleFan => {
            for i in 2..v.len() {
                primitives.push(ShapePrimitive::new(&[v[0], v[i - 1], v[i]]));
            }
        }
        ShapeKind::TriangleStrip => {
            for i in 2..v.len() {
                // odd triangles are reversed to keep the winding
                primitives.push(if i % 2 == 0 {
                    ShapePrimitive::new(&[v[i - 2], v[i - 1], v[i]])
                } else {
                    ShapePrimitive::new(&[v[i - 1], v[i - 2], v[i]])
                });
            }
        }
        ShapeKind::Quads => {
            for i in (3..v.len()).step_by(4) {
                primitives.push(ShapePrimitive::new(&[v[i - 3], v[i - 2], v[i - 1], v[i]]));
            }
        }
        ShapeKind::QuadStrip => {
            for i in (3..v.len()).step_by(2) {
                primitives.push(ShapePrimitive::new(&[v[i - 3], v[i - 2], v[i], v[i - 1]]));
            }
        }
        ShapeKind::Polygon => {}
    }
    primitives
}

// texture coordinates for vertices that have none
const TRIANGLE_UVS: [[f32; 2]; 3] = [[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]];
const QUAD_UVS: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

/// Appends a triangle or quad with its vertices' colors, normals and texture coordinates.
fn push_primitive(mesh: &mut Mesh, primitive: &ShapePrimitive, in_space: bool) {
    let (default_uvs, triangles): (&[[f32; 2]], &[u32]) = match primitive.len {
        3 => (&TRIANGLE_UVS, &[0, 1, 2]),
        4 => (&QUAD_UVS, &[0, 1, 2, 0, 2, 3]),
        _ => return,
    };
    let face_normal = primitive.normal(in_space);
    let styles = &primitive.styles[..primitive.len];

    let base_idx = if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        positions.len() as u32
    } else {
        0
    };

    if let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        positions.extend(primitive.points().iter().map(|point| point.to_array()));
    }

    if let Some(VertexAttributeValues::Float32x4(colors)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
    {
        colors.extend(styles.iter().map(VertexStyle::fill_color));
    }

    if let Some(VertexAttributeValues::Float32x3(normals)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
    {
        normals.extend(
            styles
                .iter()
                .map(|style| style.normal.unwrap_or(face_normal).to_array()),
        );
    }

    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        uvs.extend(
            styles
                .iter()
                .zip(default_uvs)
                .map(|(style, default)| style.uv.map_or(*default, |uv| uv.to_array())),
        );
    }

    if let Some(Indices::U32(indices)) = mesh.indices_mut() {
        indices.extend(triangles.iter().map(|i| base_idx + i));
    }
}
