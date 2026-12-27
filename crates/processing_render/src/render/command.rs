use bevy::ecs::entity::EntityHashMap;
use bevy::math::Affine2;
use bevy::math::Affine3A;
use bevy::prelude::*;
use bevy::render::render_resource::{BlendComponent, BlendFactor, BlendOperation, BlendState};
use processing_core::constants as consts;
use processing_core::error::{self, ProcessingError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextAlignH {
    #[default]
    Left = 0,
    Center = 1,
    Right = 2,
}

impl From<u8> for TextAlignH {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Left,
            1 => Self::Center,
            2 => Self::Right,
            _ => Self::default(),
        }
    }
}

impl TextAlignH {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::LEFT) => Some(Self::Left),
            _ if s.eq_ignore_ascii_case(consts::CENTER) => Some(Self::Center),
            _ if s.eq_ignore_ascii_case(consts::RIGHT) => Some(Self::Right),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextAlignV {
    #[default]
    Baseline = 0,
    Top = 1,
    Center = 2,
    Bottom = 3,
}

impl From<u8> for TextAlignV {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Baseline,
            1 => Self::Top,
            2 => Self::Center,
            3 => Self::Bottom,
            _ => Self::default(),
        }
    }
}

impl TextAlignV {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::BASELINE) => Some(Self::Baseline),
            _ if s.eq_ignore_ascii_case(consts::TOP) => Some(Self::Top),
            _ if s.eq_ignore_ascii_case(consts::CENTER) => Some(Self::Center),
            _ if s.eq_ignore_ascii_case(consts::BOTTOM) => Some(Self::Bottom),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextWrapMode {
    #[default]
    Word = 0,
    Char = 1,
}

impl From<u8> for TextWrapMode {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Word,
            1 => Self::Char,
            _ => Self::default(),
        }
    }
}

impl TextWrapMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::WORD) => Some(Self::Word),
            _ if s.eq_ignore_ascii_case(consts::CHAR) => Some(Self::Char),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextStyle {
    #[default]
    Normal = 0,
    Italic = 1,
    Bold = 2,
    BoldItalic = 3,
}

impl From<u8> for TextStyle {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Normal,
            1 => Self::Italic,
            2 => Self::Bold,
            3 => Self::BoldItalic,
            _ => Self::default(),
        }
    }
}

impl TextStyle {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::NORMAL) => Some(Self::Normal),
            _ if s.eq_ignore_ascii_case(consts::ITALIC) => Some(Self::Italic),
            _ if s.eq_ignore_ascii_case(consts::BOLD) => Some(Self::Bold),
            _ if s.eq_ignore_ascii_case(consts::BOLD_ITALIC) => Some(Self::BoldItalic),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum StrokeCapMode {
    #[default]
    Round = 0,
    Square = 1,
    Project = 2,
}

impl From<u8> for StrokeCapMode {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Round,
            1 => Self::Square,
            2 => Self::Project,
            _ => Self::default(),
        }
    }
}

impl StrokeCapMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::ROUND) => Some(Self::Round),
            _ if s.eq_ignore_ascii_case(consts::SQUARE) => Some(Self::Square),
            _ if s.eq_ignore_ascii_case(consts::PROJECT) => Some(Self::Project),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum StrokeJoinMode {
    #[default]
    Round = 0,
    Miter = 1,
    Bevel = 2,
}

impl From<u8> for StrokeJoinMode {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Round,
            1 => Self::Miter,
            2 => Self::Bevel,
            _ => Self::default(),
        }
    }
}

impl StrokeJoinMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::ROUND) => Some(Self::Round),
            _ if s.eq_ignore_ascii_case(consts::MITER) => Some(Self::Miter),
            _ if s.eq_ignore_ascii_case(consts::BEVEL) => Some(Self::Bevel),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ArcMode {
    /// filled as a pie, stroked along the arc only: `arc()` with no mode
    #[default]
    Default = 0,
    Open = 1,
    Chord = 2,
    Pie = 3,
}

impl From<u8> for ArcMode {
    fn from(v: u8) -> Self {
        match v {
            1 => Self::Open,
            2 => Self::Chord,
            3 => Self::Pie,
            _ => Self::default(),
        }
    }
}

impl ArcMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::OPEN) => Some(Self::Open),
            _ if s.eq_ignore_ascii_case(consts::CHORD) => Some(Self::Chord),
            _ if s.eq_ignore_ascii_case(consts::PIE) => Some(Self::Pie),
            _ => None,
        }
    }
}

/// How `vertex(x, y, u, v)` texture coordinates are read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum TextureMode {
    /// in pixels of the texture
    #[default]
    Image = 0,
    /// from 0 to 1
    Normal = 1,
}

impl From<u8> for TextureMode {
    fn from(v: u8) -> Self {
        match v {
            1 => Self::Normal,
            _ => Self::default(),
        }
    }
}

impl TextureMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::IMAGE) => Some(Self::Image),
            _ if s.eq_ignore_ascii_case(consts::NORMAL) => Some(Self::Normal),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ShapeMode {
    #[default]
    Corner = 0,
    Corners = 1,
    Center = 2,
    Radius = 3,
}

impl From<u8> for ShapeMode {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Corner,
            1 => Self::Corners,
            2 => Self::Center,
            3 => Self::Radius,
            _ => Self::default(),
        }
    }
}

impl ShapeMode {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::CORNER) => Some(Self::Corner),
            _ if s.eq_ignore_ascii_case(consts::CORNERS) => Some(Self::Corners),
            _ if s.eq_ignore_ascii_case(consts::CENTER) => Some(Self::Center),
            _ if s.eq_ignore_ascii_case(consts::RADIUS) => Some(Self::Radius),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum ShapeKind {
    #[default]
    Polygon = 0,
    Points = 1,
    Lines = 2,
    Triangles = 3,
    TriangleFan = 4,
    TriangleStrip = 5,
    Quads = 6,
    QuadStrip = 7,
}

impl From<u8> for ShapeKind {
    fn from(v: u8) -> Self {
        match v {
            0 => Self::Polygon,
            1 => Self::Points,
            2 => Self::Lines,
            3 => Self::Triangles,
            4 => Self::TriangleFan,
            5 => Self::TriangleStrip,
            6 => Self::Quads,
            7 => Self::QuadStrip,
            _ => Self::default(),
        }
    }
}

impl ShapeKind {
    pub fn parse(s: &str) -> Option<Self> {
        match () {
            _ if s.eq_ignore_ascii_case(consts::POLYGON) => Some(Self::Polygon),
            _ if s.eq_ignore_ascii_case(consts::POINTS) => Some(Self::Points),
            _ if s.eq_ignore_ascii_case(consts::LINES) => Some(Self::Lines),
            _ if s.eq_ignore_ascii_case(consts::TRIANGLES) => Some(Self::Triangles),
            _ if s.eq_ignore_ascii_case(consts::TRIANGLE_FAN) => Some(Self::TriangleFan),
            _ if s.eq_ignore_ascii_case(consts::TRIANGLE_STRIP) => Some(Self::TriangleStrip),
            _ if s.eq_ignore_ascii_case(consts::QUADS) => Some(Self::Quads),
            _ if s.eq_ignore_ascii_case(consts::QUAD_STRIP) => Some(Self::QuadStrip),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BlendMode {
    #[default]
    Blend = 0,
    Add = 1,
    Subtract = 2,
    Darkest = 3,
    Lightest = 4,
    Difference = 5,
    Exclusion = 6,
    Multiply = 7,
    Screen = 8,
    Replace = 9,
    Opaque = 10,
    Premultiplied = 11,
}

/// How a draw combines with what is behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blend {
    /// drawn solid, whatever its alpha
    Opaque,
    Equation(BlendState),
}

impl TryFrom<u8> for BlendMode {
    type Error = ProcessingError;

    fn try_from(v: u8) -> std::result::Result<Self, Self::Error> {
        match v {
            0 => Ok(Self::Blend),
            1 => Ok(Self::Add),
            2 => Ok(Self::Subtract),
            3 => Ok(Self::Darkest),
            4 => Ok(Self::Lightest),
            5 => Ok(Self::Difference),
            6 => Ok(Self::Exclusion),
            7 => Ok(Self::Multiply),
            8 => Ok(Self::Screen),
            9 => Ok(Self::Replace),
            10 => Ok(Self::Opaque),
            11 => Ok(Self::Premultiplied),
            _ => Err(ProcessingError::InvalidArgument(format!(
                "unknown blend mode: {v}"
            ))),
        }
    }
}

fn blend_factor_from_u8(v: u8) -> std::result::Result<BlendFactor, ProcessingError> {
    match v {
        0 => Ok(BlendFactor::Zero),
        1 => Ok(BlendFactor::One),
        2 => Ok(BlendFactor::Src),
        3 => Ok(BlendFactor::OneMinusSrc),
        4 => Ok(BlendFactor::SrcAlpha),
        5 => Ok(BlendFactor::OneMinusSrcAlpha),
        6 => Ok(BlendFactor::Dst),
        7 => Ok(BlendFactor::OneMinusDst),
        8 => Ok(BlendFactor::DstAlpha),
        9 => Ok(BlendFactor::OneMinusDstAlpha),
        10 => Ok(BlendFactor::SrcAlphaSaturated),
        _ => Err(ProcessingError::InvalidArgument(format!(
            "unknown blend factor: {v}"
        ))),
    }
}

fn blend_op_from_u8(v: u8) -> std::result::Result<BlendOperation, ProcessingError> {
    match v {
        0 => Ok(BlendOperation::Add),
        1 => Ok(BlendOperation::Subtract),
        2 => Ok(BlendOperation::ReverseSubtract),
        3 => Ok(BlendOperation::Min),
        4 => Ok(BlendOperation::Max),
        _ => Err(ProcessingError::InvalidArgument(format!(
            "unknown blend operation: {v}"
        ))),
    }
}

pub fn custom_blend_state(
    color_src: u8,
    color_dst: u8,
    color_op: u8,
    alpha_src: u8,
    alpha_dst: u8,
    alpha_op: u8,
) -> error::Result<BlendState> {
    Ok(BlendState {
        color: BlendComponent {
            src_factor: blend_factor_from_u8(color_src)?,
            dst_factor: blend_factor_from_u8(color_dst)?,
            operation: blend_op_from_u8(color_op)?,
        },
        alpha: BlendComponent {
            src_factor: blend_factor_from_u8(alpha_src)?,
            dst_factor: blend_factor_from_u8(alpha_dst)?,
            operation: blend_op_from_u8(alpha_op)?,
        },
    })
}

const ALPHA_ADDITIVE: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::One,
    operation: BlendOperation::Add,
};

impl BlendMode {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Blend => "BLEND",
            Self::Add => "ADD",
            Self::Subtract => "SUBTRACT",
            Self::Darkest => "DARKEST",
            Self::Lightest => "LIGHTEST",
            Self::Difference => "DIFFERENCE",
            Self::Exclusion => "EXCLUSION",
            Self::Multiply => "MULTIPLY",
            Self::Screen => "SCREEN",
            Self::Replace => "REPLACE",
            Self::Opaque => "OPAQUE",
            Self::Premultiplied => "PREMULTIPLIED",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "BLEND" => Some(Self::Blend),
            "ADD" => Some(Self::Add),
            "SUBTRACT" => Some(Self::Subtract),
            "DARKEST" => Some(Self::Darkest),
            "LIGHTEST" => Some(Self::Lightest),
            "DIFFERENCE" => Some(Self::Difference),
            "EXCLUSION" => Some(Self::Exclusion),
            "MULTIPLY" => Some(Self::Multiply),
            "SCREEN" => Some(Self::Screen),
            "REPLACE" => Some(Self::Replace),
            "OPAQUE" => Some(Self::Opaque),
            "PREMULTIPLIED" => Some(Self::Premultiplied),
            _ => None,
        }
    }

    /// `None` is the default: alpha blending where a color is translucent.
    pub const fn to_blend(self) -> Option<Blend> {
        match self {
            Self::Opaque => Some(Blend::Opaque),
            mode => match mode.equation() {
                Some(state) => Some(Blend::Equation(state)),
                None => None,
            },
        }
    }

    /// What a material set to this mode does; `Blend` always alpha blends there.
    pub fn to_material_blend(self) -> Blend {
        self.to_blend()
            .unwrap_or(Blend::Equation(BlendState::ALPHA_BLENDING))
    }

    const fn equation(self) -> Option<BlendState> {
        use BlendFactor::*;
        use BlendOperation::*;

        const fn color(
            src_factor: BlendFactor,
            dst_factor: BlendFactor,
            operation: BlendOperation,
        ) -> BlendComponent {
            BlendComponent {
                src_factor,
                dst_factor,
                operation,
            }
        }

        match self {
            Self::Blend | Self::Opaque => None,
            Self::Premultiplied => Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            Self::Add => Some(BlendState {
                color: color(SrcAlpha, One, Add),
                alpha: ALPHA_ADDITIVE,
            }),
            Self::Subtract => Some(BlendState {
                color: color(SrcAlpha, One, ReverseSubtract),
                alpha: ALPHA_ADDITIVE,
            }),
            Self::Darkest => Some(BlendState {
                color: color(One, One, Min),
                alpha: ALPHA_ADDITIVE,
            }),
            Self::Lightest => Some(BlendState {
                color: color(One, One, Max),
                alpha: ALPHA_ADDITIVE,
            }),
            // TODO: this is an approximation as we can't do abs difference in fixed function
            // blending. this should probs be a fullscreen post-process effect instead. if we
            // choose to add shader based blending, we should also consider adding more
            // blend modes
            //
            // alternatively, we could express these shader based blend modes via a generic
            // composite filter, which would more accurately reflect what is actually happening
            Self::Difference => Some(BlendState {
                color: color(One, One, ReverseSubtract),
                alpha: BlendComponent {
                    src_factor: One,
                    dst_factor: One,
                    operation: Max,
                },
            }),
            Self::Exclusion => Some(BlendState {
                color: color(OneMinusDst, OneMinusSrc, Add),
                alpha: BlendComponent {
                    src_factor: One,
                    dst_factor: OneMinusSrcAlpha,
                    operation: Add,
                },
            }),
            Self::Multiply => Some(BlendState {
                color: color(Dst, OneMinusSrcAlpha, Add),
                alpha: ALPHA_ADDITIVE,
            }),
            Self::Screen => Some(BlendState {
                color: color(OneMinusDst, One, Add),
                alpha: ALPHA_ADDITIVE,
            }),
            Self::Replace => Some(BlendState::REPLACE),
        }
    }
}

/// A light in Bevy's physical units; `crate::light` builds these from strengths.
#[derive(Debug, Clone, Copy)]
pub enum LightKind {
    Directional {
        color: Color,
        illuminance: f32,
    },
    Point {
        color: Color,
        intensity: f32,
        range: f32,
        radius: f32,
        falloff_exponent: f32,
    },
    Spot {
        color: Color,
        intensity: f32,
        range: f32,
        radius: f32,
        falloff_exponent: f32,
        inner_angle: f32,
        outer_angle: f32,
    },
}

#[derive(Debug, Clone)]
pub enum DrawCommand {
    Light(Entity),
    AmbientLight {
        color: Color,
        strength: f32,
    },
    BackgroundColor(Color),
    BackgroundImage(Entity),
    Fill(Color),
    /// per-instance albedo for `Particles`: a `compute::Buffer` of `Float4`
    /// colors indexed by tag. mutually exclusive with `Fill(Color)`.
    FillBuffer(Entity),
    NoFill,
    StrokeColor(Color),
    NoStroke,
    StrokeWeight(f32),
    StrokeCap(StrokeCapMode),
    StrokeJoin(StrokeJoinMode),
    Roughness(f32),
    Metallic(f32),
    Emissive(Color),
    Texture(Entity),
    NoTexture,
    TextureTransform(Affine2),
    Unlit,
    Tint(Color),
    NoTint,
    ImageMode(ShapeMode),
    Image {
        entity: Entity,
        dx: f32,
        dy: f32,
        d_width: Option<f32>,
        d_height: Option<f32>,
        sx: Option<f32>,
        sy: Option<f32>,
        s_width: Option<f32>,
        s_height: Option<f32>,
    },
    RectMode(ShapeMode),
    EllipseMode(ShapeMode),
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: [f32; 4], // [tl, tr, br, bl]
    },
    Ellipse {
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
    },
    Line {
        from: Vec3,
        to: Vec3,
    },
    Triangle {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
    },
    Quad {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    },
    Point {
        at: Vec3,
    },
    Arc {
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        start: f32,
        stop: f32,
        mode: ArcMode,
    },
    Bezier {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    },
    Curve {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    },
    BeginShape {
        kind: ShapeKind,
    },
    EndShape {
        close: bool,
    },
    ShapeVertex {
        position: Vec3,
        /// texture coordinate, in the current texture mode
        uv: Option<Vec2>,
    },
    ShapeBezierVertex {
        c1: Vec3,
        c2: Vec3,
        to: Vec3,
    },
    ShapeQuadraticVertex {
        c: Vec3,
        to: Vec3,
    },
    ShapeCurveVertex {
        to: Vec3,
    },
    /// The normal of the vertices that follow in this shape.
    ShapeNormal(Vec3),
    /// Whether stroke weight is in world units and shrinks with distance.
    StrokePerspective(bool),
    /// Whether translucent shapes are sorted back to front, triangle by triangle.
    DepthSort(bool),
    /// How tightly `curve()` and curve vertices fit their points; 0 is Catmull-Rom.
    CurveTightness(f32),
    TextureMode(TextureMode),
    BeginContour,
    EndContour,
    /// Draws that follow are stored in this geometry instead of drawn.
    BeginGeometry(Entity),
    EndGeometry,
    PushMatrix,
    PopMatrix,
    ResetMatrix,
    ApplyMatrix(Affine3A),
    PushStyle,
    PopStyle,
    Translate(Vec3),
    Rotate {
        angle: f32,
        axis: Vec3,
    },
    Scale(Vec3),
    ShearX {
        angle: f32,
    },
    ShearY {
        angle: f32,
    },
    Geometry(Entity),
    Particles {
        particles: Entity,
        geometry: Option<Entity>,
        topology: crate::geometry::Topology,
    },
    BlendMode(Option<Blend>),
    Material(Entity),
    Box {
        width: f32,
        height: f32,
        depth: f32,
    },
    Sphere {
        radius: f32,
        sectors: u32,
        stacks: u32,
    },
    Cylinder {
        radius: f32,
        height: f32,
        detail: u32,
    },
    Cone {
        radius: f32,
        height: f32,
        detail: u32,
    },
    Torus {
        radius: f32,
        tube_radius: f32,
        major_segments: u32,
        minor_segments: u32,
    },
    Plane {
        width: f32,
        height: f32,
    },
    Capsule {
        radius: f32,
        length: f32,
        detail: u32,
    },
    ConicalFrustum {
        radius_top: f32,
        radius_bottom: f32,
        height: f32,
        detail: u32,
    },
    Tetrahedron {
        radius: f32,
    },
    TextFont(Option<Entity>),
    TextFontFamily(String),
    TextStyle(TextStyle),
    TextWeight(f32),
    TextVariation {
        tag: [u8; 4],
        value: f32,
    },
    ClearTextVariations,
    TextFeature {
        tag: [u8; 4],
        value: u16,
    },
    NoTextFeature {
        tag: [u8; 4],
    },
    ClearTextFeatures,
    TextSize(f32),
    TextAlign {
        h: TextAlignH,
        v: TextAlignV,
    },
    TextLeading(f32),
    TextWrap(TextWrapMode),
    TextGlyphColors(Vec<Color>),
    Text {
        content: String,
        x: f32,
        y: f32,
        z: f32,
        max_w: Option<f32>,
        max_h: Option<f32>,
        /// outlines the glyphs in the stroke color; text is not stroked otherwise
        stroke_weight: Option<f32>,
    },
}

/// When a pass reads a resource a command refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// Copied into the pass when it closes, like a light's transform.
    AtClose,
    /// Read when the pass renders, like an image's pixels.
    AtRender,
}

impl DrawCommand {
    /// The entities this command refers to.
    pub fn references(&self, mut f: impl FnMut(Entity, Read)) {
        match *self {
            DrawCommand::Light(light) => f(light, Read::AtClose),
            DrawCommand::BeginGeometry(geometry) => f(geometry, Read::AtClose),
            DrawCommand::BackgroundImage(entity)
            | DrawCommand::FillBuffer(entity)
            | DrawCommand::Texture(entity)
            | DrawCommand::Image { entity, .. }
            | DrawCommand::Geometry(entity)
            | DrawCommand::Material(entity)
            | DrawCommand::TextFont(Some(entity)) => f(entity, Read::AtRender),
            DrawCommand::Particles {
                particles,
                geometry,
                ..
            } => {
                f(particles, Read::AtRender);
                if let Some(geometry) = geometry {
                    f(geometry, Read::AtRender);
                }
            }
            DrawCommand::AmbientLight { .. }
            | DrawCommand::BackgroundColor(_)
            | DrawCommand::Fill(_)
            | DrawCommand::NoFill
            | DrawCommand::StrokeColor(_)
            | DrawCommand::NoStroke
            | DrawCommand::StrokeWeight(_)
            | DrawCommand::StrokeCap(_)
            | DrawCommand::StrokeJoin(_)
            | DrawCommand::Roughness(_)
            | DrawCommand::Metallic(_)
            | DrawCommand::Emissive(_)
            | DrawCommand::NoTexture
            | DrawCommand::TextureTransform(_)
            | DrawCommand::Unlit
            | DrawCommand::Tint(_)
            | DrawCommand::NoTint
            | DrawCommand::ImageMode(_)
            | DrawCommand::RectMode(_)
            | DrawCommand::EllipseMode(_)
            | DrawCommand::Rect { .. }
            | DrawCommand::Ellipse { .. }
            | DrawCommand::Line { .. }
            | DrawCommand::Triangle { .. }
            | DrawCommand::Quad { .. }
            | DrawCommand::Point { .. }
            | DrawCommand::Arc { .. }
            | DrawCommand::Bezier { .. }
            | DrawCommand::Curve { .. }
            | DrawCommand::BeginShape { .. }
            | DrawCommand::EndShape { .. }
            | DrawCommand::ShapeVertex { .. }
            | DrawCommand::ShapeBezierVertex { .. }
            | DrawCommand::ShapeQuadraticVertex { .. }
            | DrawCommand::ShapeCurveVertex { .. }
            | DrawCommand::ShapeNormal(_)
            | DrawCommand::StrokePerspective(_)
            | DrawCommand::DepthSort(_)
            | DrawCommand::CurveTightness(_)
            | DrawCommand::TextureMode(_)
            | DrawCommand::BeginContour
            | DrawCommand::EndContour
            | DrawCommand::EndGeometry
            | DrawCommand::PushMatrix
            | DrawCommand::PopMatrix
            | DrawCommand::ResetMatrix
            | DrawCommand::ApplyMatrix(_)
            | DrawCommand::PushStyle
            | DrawCommand::PopStyle
            | DrawCommand::Translate(_)
            | DrawCommand::Rotate { .. }
            | DrawCommand::Scale(_)
            | DrawCommand::ShearX { .. }
            | DrawCommand::ShearY { .. }
            | DrawCommand::BlendMode(_)
            | DrawCommand::Box { .. }
            | DrawCommand::Sphere { .. }
            | DrawCommand::Cylinder { .. }
            | DrawCommand::Cone { .. }
            | DrawCommand::Torus { .. }
            | DrawCommand::Plane { .. }
            | DrawCommand::Capsule { .. }
            | DrawCommand::ConicalFrustum { .. }
            | DrawCommand::Tetrahedron { .. }
            | DrawCommand::TextFontFamily { .. }
            | DrawCommand::TextStyle { .. }
            | DrawCommand::TextWeight { .. }
            | DrawCommand::TextVariation { .. }
            | DrawCommand::ClearTextVariations
            | DrawCommand::TextFeature { .. }
            | DrawCommand::NoTextFeature { .. }
            | DrawCommand::ClearTextFeatures
            | DrawCommand::TextSize { .. }
            | DrawCommand::TextAlign { .. }
            | DrawCommand::TextLeading { .. }
            | DrawCommand::TextWrap { .. }
            | DrawCommand::TextGlyphColors { .. }
            | DrawCommand::Text { .. }
            | DrawCommand::TextFont(None) => {}
        }
    }

    /// What this command draws, when a geometry cannot hold it.
    pub fn unrecordable(&self) -> Option<&'static str> {
        match self {
            DrawCommand::Image { .. } => Some("an image"),
            DrawCommand::BackgroundColor(_) | DrawCommand::BackgroundImage(_) => {
                Some("a background")
            }
            DrawCommand::Light(_) | DrawCommand::AmbientLight { .. } => Some("a light"),
            DrawCommand::Particles { .. } => Some("particles"),
            _ => None,
        }
    }
}

#[derive(Debug, Default, Component)]
pub struct CommandBuffer {
    pub commands: Vec<DrawCommand>,
    /// Every entity the commands refer to, and when the pass reads it.
    pub references: EntityHashMap<Read>,
    pub(crate) recorded_style: Option<Recorded<crate::render::style::StyleStack>>,
    pub(crate) recorded_transform: Option<Recorded<crate::render::transform::TransformStack>>,
    /// How many times the canvas has been drawn or written to.
    pub changes: u64,
}

/// State after replaying the first `command_count` commands, so queries replay only the rest.
#[derive(Debug)]
pub(crate) struct Recorded<T> {
    pub command_count: usize,
    pub state: T,
}

impl CommandBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `cmd`, returning whether recorded dependencies changed.
    pub fn push(&mut self, cmd: DrawCommand) -> bool {
        let mut changed = self.commands.is_empty();
        cmd.references(|entity, read| match self.references.get_mut(&entity) {
            Some(entry) => {
                if read == Read::AtRender && *entry != Read::AtRender {
                    *entry = Read::AtRender;
                    changed = true;
                }
            }
            None => {
                self.references.insert(entity, read);
                changed = true;
            }
        });
        self.commands.push(cmd);
        self.changes += 1;
        changed
    }

    pub fn clear(&mut self) {
        self.commands.clear();
        self.references.clear();
        self.recorded_style = None;
        self.recorded_transform = None;
    }

    /// Takes the commands for a flush.
    pub fn take_commands(&mut self) -> Vec<DrawCommand> {
        self.recorded_style = None;
        self.recorded_transform = None;
        std::mem::take(&mut self.commands)
    }
}
