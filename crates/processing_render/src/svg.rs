use bevy::asset::AssetPath;
use bevy::prelude::*;
use lyon::math::point;
use lyon::path::Path;
use lyon::tessellation::{
    FillOptions, FillRule, FillTessellator, LineCap, LineJoin, StrokeOptions, StrokeTessellator,
};
use usvg::tiny_skia_path::{PathSegment, Transform as SvgTransform};

use processing_core::error::{ProcessingError, Result};

use crate::render::mesh_builder::MeshBuilder;
use crate::render::primitive::empty_mesh;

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
                    fill: path.fill().and_then(|fill| {
                        let color = paint(fill.paint(), fill.opacity().get() * opacity)?;
                        let rule = match fill.rule() {
                            usvg::FillRule::NonZero => FillRule::NonZero,
                            usvg::FillRule::EvenOdd => FillRule::EvenOdd,
                        };
                        Some((color, rule))
                    }),
                    stroke: path.stroke().and_then(|stroke| {
                        let (sx, sy) = transform.get_scale();
                        Some(SvgStroke {
                            color: paint(stroke.paint(), stroke.opacity().get() * opacity)?,
                            width: stroke.width().get() * (sx * sy).abs().sqrt(),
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

    /// The whole document as one mesh, or the element with id `name` and what it contains.
    pub fn mesh(&self, name: Option<&str>) -> Result<Mesh> {
        let mut mesh = empty_mesh();
        let mut found = name.is_none();
        for path in &self.paths {
            if let Some(name) = name
                && !path.names.iter().any(|own| own == name)
            {
                continue;
            }
            found = true;
            if path.stroke_first {
                path.tessellate_stroke(&mut mesh);
                path.tessellate_fill(&mut mesh);
            } else {
                path.tessellate_fill(&mut mesh);
                path.tessellate_stroke(&mut mesh);
            }
        }
        match (found, name) {
            (false, Some(name)) => Err(ProcessingError::InvalidArgument(format!(
                "the SVG has no element with id {name:?}"
            ))),
            _ => Ok(mesh),
        }
    }
}

impl SvgPath {
    fn tessellate_fill(&self, mesh: &mut Mesh) {
        let Some((color, rule)) = self.fill else {
            return;
        };
        let options = FillOptions::default().with_fill_rule(rule);
        let mut builder = MeshBuilder::new(mesh, color);
        FillTessellator::new()
            .tessellate_path(&self.outline, &options, &mut builder)
            .unwrap_or_else(|error| debug!("svg path not filled: {error:?}"));
    }

    fn tessellate_stroke(&self, mesh: &mut Mesh) {
        let Some(stroke) = &self.stroke else {
            return;
        };
        let options = StrokeOptions::default()
            .with_line_width(stroke.width)
            .with_line_cap(stroke.cap)
            .with_line_join(stroke.join)
            .with_miter_limit(stroke.miter_limit.max(1.0));
        let mut builder = MeshBuilder::new(mesh, stroke.color);
        StrokeTessellator::new()
            .tessellate_path(&self.outline, &options, &mut builder)
            .unwrap_or_else(|error| debug!("svg path not stroked: {error:?}"));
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
        let (min, max) = bounds(&svg.mesh(Some("torso")).unwrap());
        assert_eq!((min.x, min.y, max.x, max.y), (10.0, 10.0, 30.0, 30.0));
        let (min, max) = bounds(&svg.mesh(Some("body")).unwrap());
        assert!(min.x == 10.0 && max.x > 60.0);
        assert!(svg.mesh(Some("nope")).is_err());
        assert!(svg.mesh(None).unwrap().count_vertices() > 0);
    }

    #[test]
    fn a_transform_moves_the_path() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        let (min, max) = bounds(&svg.mesh(Some("mark")).unwrap());
        assert_eq!((min.x, max.x), (65.0, 95.0));
    }

    #[test]
    fn group_opacity_reaches_the_colors() {
        let svg = parse(DOCUMENT.as_bytes()).unwrap();
        let mesh = svg.mesh(Some("torso")).unwrap();
        let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("no colors");
        };
        assert!((colors[0][3] - 0.5).abs() < 0.01);
    }
}
