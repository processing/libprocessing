use bevy::asset::AssetPath;
use bevy::math::{Affine3A, Vec3A};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use lyon::math::point;
use lyon::path::Path;
use lyon::tessellation::{
    FillOptions, FillRule, FillTessellator, LineCap, LineJoin, StrokeOptions, StrokeTessellator,
};
use usvg::tiny_skia_path::{PathSegment, Transform as SvgTransform};

use processing_core::error::{ProcessingError, Result};

use crate::render::BATCH_INDEX_STEP;
use crate::render::mesh_builder::MeshBuilder;
use crate::render::primitive::{bake_transform, empty_mesh};

/// A parsed SVG document: its size and its paths, in drawing order.
#[derive(Component)]
pub struct Svg {
    pub width: f32,
    pub height: f32,
    paths: Vec<SvgPath>,
}

struct SvgPath {
    /// the path's own id, then the ids of the groups around it
    names: Vec<String>,
    outline: Path,
    /// the outline before its transform, which its stroke is widened in
    local: Path,
    transform: Affine3A,
    fill: Option<(Color, FillRule)>,
    stroke: Option<SvgStroke>,
    stroke_first: bool,
}

struct SvgStroke {
    color: Color,
    width: f32,
    cap: LineCap,
    join: LineJoin,
    miter_limit: f32,
}

fn error(e: impl std::fmt::Display) -> ProcessingError {
    ProcessingError::SvgLoadError(e.to_string())
}

pub fn parse(data: &[u8]) -> Result<Svg> {
    let options = usvg::Options::default();
    let resolvers = usvg::Resolvers::default();
    let tree = usvg::Tree::from_data(data, &options, &resolvers).map_err(error)?;
    let mut paths = Vec::new();
    collect(tree.root(), &mut Vec::new(), 1.0, &mut paths);
    Ok(Svg {
        width: tree.size().width(),
        height: tree.size().height(),
        paths,
    })
}

fn collect(group: &usvg::Group, names: &mut Vec<String>, opacity: f32, paths: &mut Vec<SvgPath>) {
    let opacity = opacity * group.opacity().get();
    let named = !group.id().is_empty();
    if named {
        names.push(group.id().to_string());
    }
    for node in group.children() {
        match node {
            usvg::Node::Group(group) => collect(group, names, opacity, paths),
            usvg::Node::Path(path) if path.is_visible() => {
                let mut path_names = Vec::with_capacity(names.len() + 1);
                if !path.id().is_empty() {
                    path_names.push(path.id().to_string());
                }
                path_names.extend(names.iter().rev().cloned());
                let transform = path.abs_transform();
                paths.push(SvgPath {
                    names: path_names,
                    outline: outline(path.data(), transform),
                    local: outline(path.data(), SvgTransform::identity()),
                    transform: Affine3A::from_cols(
                        Vec3A::new(transform.sx, transform.ky, 0.0),
                        Vec3A::new(transform.kx, transform.sy, 0.0),
                        Vec3A::Z,
                        Vec3A::new(transform.tx, transform.ty, 0.0),
                    ),
                    fill: path.fill().and_then(|fill| {
                        let color = paint(fill.paint(), fill.opacity().get() * opacity)?;
                        let rule = match fill.rule() {
                            usvg::FillRule::NonZero => FillRule::NonZero,
                            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                        };
                        Some((color, rule))
                    }),
                    stroke: path.stroke().and_then(|stroke| {
                        Some(SvgStroke {
                            color: paint(stroke.paint(), stroke.opacity().get() * opacity)?,
                            width: stroke.width().get(),
                            cap: match stroke.linecap() {
                                usvg::LineCap::Butt => LineCap::Butt,
                                usvg::LineCap::Round => LineCap::Round,
                                usvg::LineCap::Square => LineCap::Square,
                            },
                            join: match stroke.linejoin() {
                                usvg::LineJoin::Round => LineJoin::Round,
                                usvg::LineJoin::Bevel => LineJoin::Bevel,
                                _ => LineJoin::Miter,
                            },
                            miter_limit: stroke.miterlimit().get(),
                        })
                    }),
                    stroke_first: path.paint_order() == usvg::PaintOrder::StrokeAndFill,
                });
            }
            _ => {}
        }
    }
    if named {
        names.pop();
    }
}

/// A flat color for a paint; a gradient gives the color of its first stop.
fn paint(paint: &usvg::Paint, opacity: f32) -> Option<Color> {
    let (color, opacity) = match paint {
        usvg::Paint::Color(color) => (*color, opacity),
        usvg::Paint::LinearGradient(gradient) => {
            let stop = gradient.stops().first()?;
            (stop.color(), opacity * stop.opacity().get())
        }
        usvg::Paint::RadialGradient(gradient) => {
            let stop = gradient.stops().first()?;
            (stop.color(), opacity * stop.opacity().get())
        }
        usvg::Paint::Pattern(_) => return None,
    };
    Some(Color::srgba_u8(
        color.red,
        color.green,
        color.blue,
        (opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
    ))
}

fn outline(data: &usvg::tiny_skia_path::Path, transform: SvgTransform) -> Path {
    let place = |p: usvg::tiny_skia_path::Point| {
        let mut p = p;
        transform.map_point(&mut p);
        point(p.x, p.y)
    };
    let mut builder = Path::builder();
    let mut open = false;
    for segment in data.segments() {
        match segment {
            PathSegment::MoveTo(to) => {
                if open {
                    builder.end(false);
                }
                builder.begin(place(to));
                open = true;
            }
            PathSegment::LineTo(to) => {
                builder.line_to(place(to));
            }
            PathSegment::QuadTo(c, to) => {
                builder.quadratic_bezier_to(place(c), place(to));
            }
            PathSegment::CubicTo(c1, c2, to) => {
                builder.cubic_bezier_to(place(c1), place(c2), place(to));
            }
            PathSegment::Close => {
                if open {
                    builder.end(true);
                    open = false;
                }
            }
        }
    }
    if open {
        builder.end(false);
    }
    builder.build()
}

impl Svg {
    /// Every id a path can be picked by, each once, in document order.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for path in &self.paths {
            for name in path.names.iter().rev() {
                if !names.contains(name) {
                    names.push(name.clone());
                }
            }
        }
        names
    }

    /// The whole document, or the element with id `name` and what it contains.
    pub fn meshes(&self, name: Option<&str>) -> Result<SvgMeshes> {
        let mut meshes = SvgMeshes {
            fill: empty_mesh(),
            stroke: empty_mesh(),
            unpainted_fill: empty_mesh(),
            unpainted_stroke: empty_mesh(),
            layers: 0,
        };
        let mut found = name.is_none();
        for path in &self.paths {
            if let Some(name) = name
                && !path.names.iter().any(|own| own == name)
            {
                continue;
            }
            found = true;
            // the strokes draw one layer after the fills
            let (fill_layer, stroke_layer) = match (path.stroke_first, meshes.layers) {
                (false, first) => (first, first),
                (true, first) => (first + 2, first),
            };
            meshes.layers += if path.stroke_first { 3 } else { 2 };

            let target = match path.fill {
                Some(_) => &mut meshes.fill,
                None => &mut meshes.unpainted_fill,
            };
            let first = target.count_vertices();
            path.tessellate_fill(target);
            raise(target, first, fill_layer);

            let target = match path.stroke {
                Some(_) => &mut meshes.stroke,
                None => &mut meshes.unpainted_stroke,
            };
            let first = target.count_vertices();
            path.tessellate_stroke(target);
            raise(target, first, stroke_layer);
        }
        match (found, name) {
            (false, Some(name)) => Err(ProcessingError::InvalidArgument(format!(
                "the SVG has no element with id {name:?}"
            ))),
            _ => Ok(meshes),
        }
    }
}

/// An SVG's fills and strokes as triangles, layered in z to keep their drawing order.
pub struct SvgMeshes {
    pub fill: Mesh,
    pub stroke: Mesh,
    /// white fills for the paths the file does not fill
    pub unpainted_fill: Mesh,
    /// white strokes for the paths the file does not stroke
    pub unpainted_stroke: Mesh,
    /// the draw layers the meshes span
    pub layers: u32,
}

/// Moves the vertices from `first` on to a draw layer.
fn raise(mesh: &mut Mesh, first: usize, layer: u32) {
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    else {
        return;
    };
    let z = layer as f32 * BATCH_INDEX_STEP;
    for position in positions.iter_mut().skip(first) {
        position[2] = z;
    }
}

impl SvgPath {
    fn tessellate_fill(&self, mesh: &mut Mesh) {
        let (color, rule) = self.fill.unwrap_or((Color::WHITE, FillRule::NonZero));
        let options = FillOptions::default().with_fill_rule(rule);
        let mut builder = MeshBuilder::new(mesh, color);
        FillTessellator::new()
            .tessellate_path(&self.outline, &options, &mut builder)
            .unwrap_or_else(|error| debug!("svg path not filled: {error:?}"));
    }

    fn tessellate_stroke(&self, mesh: &mut Mesh) {
        let Some(stroke) = &self.stroke else {
            let mut builder = MeshBuilder::new(mesh, Color::WHITE);
            StrokeTessellator::new()
                .tessellate_path(&self.outline, &StrokeOptions::default(), &mut builder)
                .unwrap_or_else(|error| debug!("svg path not stroked: {error:?}"));
            return;
        };
        // widened before the transform, which then scales each side by its own direction
        let scale = self
            .transform
            .matrix3
            .x_axis
            .length()
            .max(self.transform.matrix3.y_axis.length());
        let options = StrokeOptions::default()
            .with_line_width(stroke.width)
            .with_line_cap(stroke.cap)
            .with_line_join(stroke.join)
            .with_miter_limit(stroke.miter_limit.max(1.0))
            .with_tolerance(StrokeOptions::DEFAULT_TOLERANCE / scale.max(f32::EPSILON));
        let first_vertex = mesh.count_vertices();
        let first_index = mesh.indices().map_or(0, |indices| indices.len());
        let mut builder = MeshBuilder::new(mesh, stroke.color);
        StrokeTessellator::new()
            .tessellate_path(&self.local, &options, &mut builder)
            .unwrap_or_else(|error| debug!("svg path not stroked: {error:?}"));
        bake_transform(mesh, first_vertex, first_index, self.transform);
    }
}

/// Reads the bytes at `path` from its asset source.
pub async fn read(server: AssetServer, path: AssetPath<'static>) -> Result<Vec<u8>> {
    let failed = |e: &dyn std::fmt::Display| error(format!("{path}: {e}"));
    let source = server.get_source(path.source()).map_err(|e| failed(&e))?;
    let mut reader = source
        .reader()
        .read(path.path_cow().clone_owned())
        .await
        .map_err(|e| failed(&e))?;
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .await
        .map_err(|e| failed(&e))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCUMENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="50">
        <g id="body" opacity="0.5">
            <rect id="torso" x="10" y="10" width="20" height="20" fill="#ff0000"/>
            <circle id="head" cx="50" cy="20" r="10" fill="none" stroke="#0000ff" stroke-width="2"/>
        </g>
        <path id="mark" d="M 60 10 L 90 10 L 75 40 Z" fill="#00ff00" transform="translate(5 0)"/>
        <rect x="0" y="0" width="5" height="5"/>
    </svg>"##;

    fn bounds(mesh: &Mesh) -> (Vec3, Vec3) {
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let points = positions.iter().map(|p| Vec3::from(*p));
        (
            points.clone().fold(Vec3::MAX, Vec3::min),
            points.fold(Vec3::MIN, Vec3::max),
        )
    }

    #[test]
    fn the_document_has_a_size_and_names() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        assert_eq!((svg.width, svg.height), (100.0, 50.0));
        assert_eq!(svg.names(), ["body", "torso", "head", "mark"]);
    }

    #[test]
    fn an_element_is_picked_by_its_id_or_its_group() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        let (min, max) = bounds(&svg.meshes(Some("torso")).unwrap().fill);
        assert_eq!((min.x, min.y, max.x, max.y), (10.0, 10.0, 30.0, 30.0));
        let body = svg.meshes(Some("body")).unwrap();
        assert_eq!(bounds(&body.fill).0.x, 10.0);
        assert!(bounds(&body.stroke).1.x > 60.0);
        assert!(svg.meshes(Some("nope")).is_err());
        assert!(svg.meshes(None).unwrap().fill.count_vertices() > 0);
    }

    #[test]
    fn a_transform_moves_the_path() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        let (min, max) = bounds(&svg.meshes(Some("mark")).unwrap().fill);
        assert_eq!((min.x, max.x), (65.0, 95.0));
    }

    #[test]
    fn a_stroke_is_scaled_with_its_path() {
        let svg = parse(
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="20">
            <g transform="scale(4,1)">
              <rect x="5" y="5" width="10" height="10" fill="none" stroke="#000000" stroke-width="2"/>
            </g></svg>"##,
        )
        .unwrap();
        let meshes = svg.meshes(None).unwrap();
        let (low, high) = bounds(&meshes.stroke);
        assert!((low.x - 16.0).abs() < 0.01 && (high.x - 64.0).abs() < 0.01);
        assert!((low.y - 4.0).abs() < 0.01 && (high.y - 16.0).abs() < 0.01);
    }

    #[test]
    fn each_path_takes_a_fill_layer_and_a_stroke_layer() {
        let document = r##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
            <rect width="4" height="4" fill="#ff0000" stroke="#000000"/>
            <rect width="4" height="4" fill="#00ff00"/>
            <rect width="4" height="4" fill="#0000ff" stroke="#000000"/>
        </svg>"##;
        let meshes = parse(document.as_bytes()).unwrap().meshes(None).unwrap();
        assert_eq!(meshes.layers, 6);
        let step = BATCH_INDEX_STEP;
        let (low, high) = bounds(&meshes.fill);
        assert_eq!((low.z, high.z), (0.0, 4.0 * step));
        let (low, high) = bounds(&meshes.stroke);
        assert_eq!((low.z, high.z), (0.0, 4.0 * step));
        let (low, high) = bounds(&meshes.unpainted_stroke);
        assert_eq!((low.z, high.z), (2.0 * step, 2.0 * step));
        assert_eq!(meshes.unpainted_fill.count_vertices(), 0);
    }

    #[test]
    fn group_opacity_reaches_the_colors() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        let mesh = svg.meshes(Some("torso")).unwrap().fill;
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("no colors");
        };
        assert!((colors[0][3] - 0.5).abs() < 0.01);
    }
}
