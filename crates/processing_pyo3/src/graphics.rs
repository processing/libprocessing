use crate::color::{ColorMode, extract_color_with_mode, parse_numeric};
use crate::glfw::GlfwContext;
use crate::input;
use crate::math::{Vec3Like, extract_vec2, extract_vec3};
use bevy::{
    color::{ColorToPacked, LinearRgba, Srgba},
    math::{Affine3A, Mat4, Vec2, Vec3, Vec4},
    prelude::{Entity, Transform},
    render::render_resource::{Extent3d, TextureFormat},
};
use processing::prelude::*;
use processing_render::color::pixel_to_srgba;
use pyo3::{
    exceptions::{PyIndexError, PyRuntimeError, PyValueError},
    prelude::*,
    types::{PyDict, PyFloat, PyInt, PyList, PyString, PyTuple},
};
use std::sync::Mutex;

#[cfg(feature = "cuda")]
use crate::cuda::CudaImage;

/// Flatten `*args` of numbers (or a single list/tuple of numbers) into a `Vec<f32>`.
fn flatten_floats(args: &Bound<'_, PyTuple>) -> PyResult<Vec<f32>> {
    if args.len() == 1
        && let Ok(seq) = args.get_item(0)?.extract::<Vec<f32>>()
    {
        return Ok(seq);
    }
    let mut out = Vec::with_capacity(args.len());
    for item in args.iter() {
        out.push(item.extract::<f32>()?);
    }
    Ok(out)
}

/// Build a Python list of `Color` objects from linear-RGBA pixels.
fn pixels_to_pylist(py: Python<'_>, pixels: &[LinearRgba]) -> PyResult<Py<PyList>> {
    let colors = pixels
        .iter()
        .map(|p| crate::color::PyColor(bevy::prelude::Color::Srgba(pixel_to_srgba(*p))));
    Ok(PyList::new(py, colors)?.unbind())
}

fn pixel_item_error() -> PyErr {
    PyValueError::new_err(
        "pixels must contain Color values, numbers or sequences of 1 to 4 numbers",
    )
}

/// One number as a stored value: a whole number is 8-bit, a fraction is stored as given.
fn stored_value(value: &Bound<'_, PyAny>) -> PyResult<f32> {
    if value.is_instance_of::<PyInt>() {
        return Ok(value.extract::<i64>()? as f32 / 255.0);
    }
    value.extract::<f32>()
}

/// The pixel that stores plain numbers in `format`. As many numbers as the format has channels
/// fill them in order; otherwise one is gray, two gray and alpha, three RGB and four RGBA.
fn stored_pixel(numbers: &[Bound<'_, PyAny>], format: TextureFormat) -> PyResult<LinearRgba> {
    let values = numbers
        .iter()
        .map(stored_value)
        .collect::<PyResult<Vec<f32>>>()?;
    let channels = processing_render::image::channel_count(format)
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    let stored = match *values.as_slice() {
        [r] if channels == 1 => [r, 0.0, 0.0, 1.0],
        [r, g] if channels == 2 => [r, g, 0.0, 1.0],
        [v] => [v, v, v, 1.0],
        [v, a] => [v, v, v, a],
        [r, g, b] => [r, g, b, 1.0],
        [r, g, b, a] => [r, g, b, a],
        _ => return Err(pixel_item_error()),
    };
    Ok(processing_render::image::pixel_from_stored(format, stored))
}

/// The numbers in `value`: a number, a vector, or a tuple or list of numbers.
fn numbers<'py>(value: &Bound<'py, PyAny>) -> Option<Vec<Bound<'py, PyAny>>> {
    if value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>() {
        return Some(vec![value.clone()]);
    }
    if value.is_instance_of::<PyString>() {
        return None;
    }
    value.try_iter().ok()?.collect::<PyResult<Vec<_>>>().ok()
}

fn is_color(value: &Bound<'_, PyAny>) -> bool {
    value.is_instance_of::<crate::color::PyColor>() || value.is_instance_of::<PyString>()
}

/// The pixel `set(x, y, ...)` writes: a `Color` or hex string is converted to the format, and
/// plain numbers are the values to store.
fn pixel_arg(args: &Bound<'_, PyTuple>, format: TextureFormat) -> PyResult<LinearRgba> {
    if args.get_item(0).is_ok_and(|first| is_color(&first)) {
        return extract_color_with_mode(args, &ColorMode::default()).map(LinearRgba::from);
    }
    let parts: Vec<_> = args.iter().collect();
    match parts.as_slice() {
        [one] => stored_pixel(&numbers(one).ok_or_else(pixel_item_error)?, format),
        _ => stored_pixel(&parts, format),
    }
}

/// The pixels a Python sequence holds, for `format`: `Color` values are converted, numbers and
/// sequences of numbers are the values to store.
fn pyseq_to_pixels(seq: &Bound<'_, PyAny>, format: TextureFormat) -> PyResult<Vec<LinearRgba>> {
    let mut out = Vec::with_capacity(seq.len().unwrap_or(0));
    for item in seq.try_iter()? {
        let item = item?;
        out.push(if let Ok(c) = item.extract::<crate::color::PyColor>() {
            LinearRgba::from(c.0)
        } else {
            stored_pixel(&numbers(&item).ok_or_else(pixel_item_error)?, format)
                .map_err(|_| pixel_item_error())?
        });
    }
    Ok(out)
}

/// What a pixel's format stores for it, as four numbers.
fn stored_tuple(pixel: Option<LinearRgba>, format: TextureFormat) -> (f32, f32, f32, f32) {
    match pixel {
        Some(pixel) => processing_render::image::stored_from_pixel(format, pixel).into(),
        None => (0.0, 0.0, 0.0, 0.0),
    }
}

/// Resolve the sequence `update_pixels()` should write: an explicit argument if
/// given, otherwise the buffer cached by `load_pixels()`.
fn resolve_pixels_arg<'py>(
    py: Python<'py>,
    pixels: Option<&Bound<'py, PyAny>>,
    cache: &Mutex<Option<Py<PyList>>>,
) -> PyResult<Bound<'py, PyAny>> {
    match pixels {
        Some(p) => Ok(p.clone()),
        None => {
            let cached = cache.lock().unwrap().as_ref().map(|l| l.clone_ref(py));
            match cached {
                Some(list) => Ok(list.into_bound(py).into_any()),
                None => Err(PyRuntimeError::new_err(
                    "update_pixels() called before load_pixels()",
                )),
            }
        }
    }
}

fn rt_err(e: impl std::fmt::Display) -> PyErr {
    PyRuntimeError::new_err(format!("{e}"))
}

/// Composite mode code for `mask()` (see `filters/composite.wgsl`).
const COMPOSITE_MODE_MASK: u32 = 10;
/// Composite mode code for `copy()` — REPLACE (matches `BlendMode::Replace`).
const COMPOSITE_MODE_REPLACE: u32 = 9;

/// Normalize a pixel rect `(x, y, w, h)` to uv-space `(x0, y0, x1, y1)`; `None`
/// means the full `(0, 0, 1, 1)` extent.
fn normalize_rect(rect: Option<[f32; 4]>, w: f32, h: f32) -> [f32; 4] {
    match rect {
        None => [0.0, 0.0, 1.0, 1.0],
        Some([x, y, rw, rh]) => [x / w, y / h, (x + rw) / w, (y + rh) / h],
    }
}

/// Normalize a source pixel rect against the source image's own dimensions.
fn normalize_src_rect(entity: Entity, rect: Option<[f32; 4]>) -> PyResult<[f32; 4]> {
    match rect {
        None => Ok([0.0, 0.0, 1.0, 1.0]),
        Some(r) => {
            let (w, h) = image_size(entity).map_err(rt_err)?;
            Ok(normalize_rect(Some(r), w as f32, h as f32))
        }
    }
}

/// What a filter writes: a graphics, or an image's own pixels.
#[derive(Clone, Copy)]
enum FilterTarget {
    Graphics(Entity),
    Image(Entity),
}

impl FilterTarget {
    fn apply(self, filter: Entity) -> PyResult<()> {
        match self {
            FilterTarget::Graphics(entity) => graphics_apply_filter(entity, filter),
            FilterTarget::Image(entity) => image_apply_filter(entity, filter),
        }
        .map_err(rt_err)
    }

    fn is(self, other: &Bound<'_, PyAny>) -> bool {
        match self {
            FilterTarget::Graphics(entity) => other
                .extract::<PyRef<Graphics>>()
                .is_ok_and(|g| g.entity == entity),
            FilterTarget::Image(entity) => other
                .extract::<PyRef<Image>>()
                .is_ok_and(|i| i.entity == entity),
        }
    }
}

/// Run the built-in composite filter: blend the `src` texture into `dst`
/// using `mode`, with normalized src/dst rects. This is the
/// shader-based composite pass shared by `copy`/`blend`/`mask`.
fn composite_apply(
    dst: FilterTarget,
    src: Entity,
    mode: u32,
    src_rect: [f32; 4],
    dst_rect: [f32; 4],
    opacity: f32,
) -> PyResult<()> {
    use shader_value::ShaderValue;
    let filter = filter_composite().map_err(rt_err)?;
    filter_set(filter, "src", ShaderValue::Texture(src)).map_err(rt_err)?;
    filter_set(filter, "mode", ShaderValue::UInt(mode)).map_err(rt_err)?;
    filter_set(filter, "opacity", ShaderValue::Float(opacity)).map_err(rt_err)?;
    filter_set(filter, "src_rect", ShaderValue::Float4(src_rect)).map_err(rt_err)?;
    filter_set(filter, "dst_rect", ShaderValue::Float4(dst_rect)).map_err(rt_err)?;
    dst.apply(filter)
}

/// `blend()` onto a `width` x `height` target.
fn blend_into(
    dst: FilterTarget,
    (width, height): (f32, f32),
    src: &Bound<'_, PyAny>,
    mode: &PyBlendMode,
    src_rect: Option<[f32; 4]>,
    dst_rect: Option<[f32; 4]>,
    opacity: f32,
) -> PyResult<()> {
    let code = mode.composite_mode().ok_or_else(|| {
        PyValueError::new_err(
            "blend(): custom blend modes are unsupported here; use a named mode \
             (BLEND, ADD, SUBTRACT, DARKEST, LIGHTEST, DIFFERENCE, EXCLUSION, \
             MULTIPLY, SCREEN, REPLACE)",
        )
    })?;
    let src_entity = src.extract::<ImageRef>()?.texture()?;
    let sr = normalize_src_rect(src_entity, src_rect)?;
    let dr = normalize_rect(dst_rect, width, height);
    composite_apply(dst, src_entity, code, sr, dr, opacity)
}

/// `copy()` onto a `width` x `height` target, from a source or from the target itself.
fn copy_into(
    dst: FilterTarget,
    (width, height): (f32, f32),
    src: Option<Bound<'_, PyAny>>,
    rects: Option<[f32; 8]>,
    src_rect: Option<[f32; 4]>,
    dst_rect: Option<[f32; 4]>,
) -> PyResult<()> {
    let (src_rect, dst_rect) = match rects {
        Some([sx, sy, sw, sh, dx, dy, dw, dh]) => (Some([sx, sy, sw, sh]), Some([dx, dy, dw, dh])),
        None => (src_rect, dst_rect),
    };
    let dr = normalize_rect(dst_rect, width, height);

    // the target as its own source
    let own = match &src {
        None => true,
        Some(src) => dst.is(src),
    };
    if own {
        use shader_value::ShaderValue;
        let sr = normalize_rect(src_rect, width, height);
        let filter = filter_copy_region().map_err(rt_err)?;
        filter_set(filter, "src_rect", ShaderValue::Float4(sr)).map_err(rt_err)?;
        filter_set(filter, "dst_rect", ShaderValue::Float4(dr)).map_err(rt_err)?;
        return dst.apply(filter);
    }

    let src_entity = src.unwrap().extract::<ImageRef>()?.texture()?;
    let sr = normalize_src_rect(src_entity, src_rect)?;
    composite_apply(dst, src_entity, COMPOSITE_MODE_REPLACE, sr, dr, 1.0)
}

/// `mask()`: the brightness of `mask` becomes the target's alpha.
fn mask_into(dst: FilterTarget, mask: &Bound<'_, PyAny>) -> PyResult<()> {
    let src_entity = mask.extract::<ImageRef>()?.texture()?;
    composite_apply(
        dst,
        src_entity,
        COMPOSITE_MODE_MASK,
        [0.0, 0.0, 1.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
    )
}

/// Write raw sRGB RGBA bytes to a PNG file on disk.
fn write_png_file(path: &str, width: u32, height: u32, rgba: &[u8]) -> PyResult<()> {
    let lower = path.to_lowercase();
    if !lower.ends_with(".png") {
        return Err(PyValueError::new_err(format!(
            "save() currently supports only .png files, got {path:?}"
        )));
    }
    let file = std::fs::File::create(path)
        .map_err(|e| PyRuntimeError::new_err(format!("create {path}: {e}")))?;
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder
        .write_header()
        .map_err(|e| PyRuntimeError::new_err(format!("PNG header: {e}")))?;
    writer
        .write_image_data(rgba)
        .map_err(|e| PyRuntimeError::new_err(format!("PNG write: {e}")))
}

/// Parse Processing-style `applyMatrix`/`setMatrix` arguments into an `Affine3A`:
/// 6 values for a 2D affine (`n00 n01 n02 n10 n11 n12`) or 16 values for a full
/// 3D matrix in row-major order (matching Processing; glam is column-major).
fn affine_from_matrix_args(args: &Bound<'_, PyTuple>) -> PyResult<Affine3A> {
    let v = flatten_floats(args)?;
    let mat = match v.len() {
        6 => Mat4::from_cols_array(&[
            v[0], v[3], 0.0, 0.0, //
            v[1], v[4], 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            v[2], v[5], 0.0, 1.0,
        ]),
        16 => {
            let mut arr = [0.0f32; 16];
            arr.copy_from_slice(&v);
            Mat4::from_cols_array(&arr).transpose()
        }
        n => {
            return Err(PyValueError::new_err(format!(
                "matrix expects 6 (2D) or 16 (3D) values, got {n}"
            )));
        }
    };
    Ok(Affine3A::from_mat4(mat))
}

#[cfg(feature = "cuda")]
fn cuda_import_from_interface(
    entity: bevy::prelude::Entity,
    obj: &pyo3::Bound<'_, pyo3::PyAny>,
) -> PyResult<()> {
    let interface = obj
        .getattr("__cuda_array_interface__")?
        .cast_into::<PyDict>()?;

    let data_tuple: (u64, bool) = interface
        .get_item("data")?
        .ok_or_else(|| PyRuntimeError::new_err("missing 'data' in __cuda_array_interface__"))?
        .extract()?;
    let src_ptr = data_tuple.0;

    let shape: Vec<usize> = interface
        .get_item("shape")?
        .ok_or_else(|| PyRuntimeError::new_err("missing 'shape' in __cuda_array_interface__"))?
        .extract()?;

    let typestr: String = interface
        .get_item("typestr")?
        .ok_or_else(|| PyRuntimeError::new_err("missing 'typestr' in __cuda_array_interface__"))?
        .extract()?;

    let elem_size = processing_cuda::elem_size_for_typestr(&typestr)
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    let total_elements: usize = shape.iter().product();
    let byte_size = (total_elements * elem_size) as u64;

    processing_cuda::cuda_import(entity, src_ptr, byte_size)
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
}

#[pyclass(name = "BlendMode", from_py_object)]
#[derive(Clone)]
pub struct PyBlendMode {
    /// `None` is `BLEND`, the default
    pub(crate) blend: Option<Blend>,
    name: Option<&'static str>,
}

impl PyBlendMode {
    pub(crate) const fn from_preset(mode: BlendMode) -> Self {
        Self {
            blend: mode.to_blend(),
            name: Some(mode.name()),
        }
    }

    /// The composite-shader mode code (the `BlendMode` discriminant) for this
    /// blend mode, or `None` for custom modes with no named preset.
    pub(crate) fn composite_mode(&self) -> Option<u32> {
        self.name
            .and_then(BlendMode::from_name)
            // the compositor has no code past `REPLACE`
            .filter(|m| *m as u32 <= BlendMode::Replace as u32)
            .map(|m| m as u32)
    }

    /// What a material set to this mode does; `BLEND` always alpha blends there.
    pub(crate) fn material_blend(&self) -> Blend {
        self.blend.unwrap_or(Blend::Equation(
            bevy::render::render_resource::BlendState::ALPHA_BLENDING,
        ))
    }

    pub(crate) fn is_opaque(&self) -> bool {
        self.blend == Some(Blend::Opaque)
    }
}

#[pymethods]
impl PyBlendMode {
    #[new]
    #[pyo3(signature = (*, color_src, color_dst, color_op, alpha_src, alpha_dst, alpha_op))]
    fn new(
        color_src: u8,
        color_dst: u8,
        color_op: u8,
        alpha_src: u8,
        alpha_dst: u8,
        alpha_op: u8,
    ) -> PyResult<Self> {
        let blend_state = custom_blend_state(
            color_src, color_dst, color_op, alpha_src, alpha_dst, alpha_op,
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self {
            blend: Some(Blend::Equation(blend_state)),
            name: None,
        })
    }

    fn __repr__(&self) -> String {
        match self.name {
            Some(name) => format!("BlendMode.{name}"),
            None => "BlendMode(custom)".to_string(),
        }
    }

    #[classattr]
    const ZERO: u8 = 0;
    #[classattr]
    const ONE: u8 = 1;
    #[classattr]
    const SRC_COLOR: u8 = 2;
    #[classattr]
    const ONE_MINUS_SRC_COLOR: u8 = 3;
    #[classattr]
    const SRC_ALPHA: u8 = 4;
    #[classattr]
    const ONE_MINUS_SRC_ALPHA: u8 = 5;
    #[classattr]
    const DST_COLOR: u8 = 6;
    #[classattr]
    const ONE_MINUS_DST_COLOR: u8 = 7;
    #[classattr]
    const DST_ALPHA: u8 = 8;
    #[classattr]
    const ONE_MINUS_DST_ALPHA: u8 = 9;
    #[classattr]
    const SRC_ALPHA_SATURATED: u8 = 10;

    #[classattr]
    const OP_ADD: u8 = 0;
    #[classattr]
    const OP_SUBTRACT: u8 = 1;
    #[classattr]
    const OP_REVERSE_SUBTRACT: u8 = 2;
    #[classattr]
    const OP_MIN: u8 = 3;
    #[classattr]
    const OP_MAX: u8 = 4;
}

/// Configures how an image is sampled when drawn.
///
/// Controls texture filtering and edge wrapping behavior.
///
/// - `filter` — `LINEAR` (smooth, default) or `NEAREST` (pixelated).
/// - `wrap` — `CLAMP` (default), `REPEAT`, or `MIRROR`.
///   Use `wrap_x`/`wrap_y` to set each axis independently.
#[pyclass(from_py_object)]
#[derive(Clone)]
pub struct Sampler {
    pub(crate) filter: u8,
    pub(crate) wrap_x: u8,
    pub(crate) wrap_y: u8,
}

impl Sampler {
    fn parse_filter(s: &str) -> PyResult<u8> {
        match () {
            _ if s.eq_ignore_ascii_case(constants::LINEAR) => Ok(0),
            _ if s.eq_ignore_ascii_case(constants::NEAREST) => Ok(1),
            _ => Err(PyValueError::new_err(format!(
                "unknown filter: {s:?} (expected {:?} or {:?})",
                constants::LINEAR,
                constants::NEAREST
            ))),
        }
    }

    fn parse_wrap(s: &str) -> PyResult<u8> {
        match () {
            _ if s.eq_ignore_ascii_case(constants::CLAMP) => Ok(0),
            _ if s.eq_ignore_ascii_case(constants::REPEAT) => Ok(1),
            _ if s.eq_ignore_ascii_case(constants::MIRROR) => Ok(2),
            _ => Err(PyValueError::new_err(format!(
                "unknown wrap: {s:?} (expected {:?}, {:?}, or {:?})",
                constants::CLAMP,
                constants::REPEAT,
                constants::MIRROR
            ))),
        }
    }

    fn filter_name(filter: u8) -> &'static str {
        match filter {
            0 => constants::LINEAR,
            1 => constants::NEAREST,
            _ => "?",
        }
    }

    fn wrap_name(wrap: u8) -> &'static str {
        match wrap {
            0 => constants::CLAMP,
            1 => constants::REPEAT,
            2 => constants::MIRROR,
            _ => "?",
        }
    }
}

#[pymethods]
impl Sampler {
    #[new]
    #[pyo3(signature = (*, filter=constants::LINEAR, wrap=constants::CLAMP, wrap_x=None, wrap_y=None))]
    fn new(filter: &str, wrap: &str, wrap_x: Option<&str>, wrap_y: Option<&str>) -> PyResult<Self> {
        let wrap_default = Self::parse_wrap(wrap)?;
        Ok(Self {
            filter: Self::parse_filter(filter)?,
            wrap_x: wrap_x
                .map(Self::parse_wrap)
                .transpose()?
                .unwrap_or(wrap_default),
            wrap_y: wrap_y
                .map(Self::parse_wrap)
                .transpose()?
                .unwrap_or(wrap_default),
        })
    }

    fn __repr__(&self) -> String {
        format!(
            "Sampler(filter={:?}, wrap_x={:?}, wrap_y={:?})",
            Self::filter_name(self.filter),
            Self::wrap_name(self.wrap_x),
            Self::wrap_name(self.wrap_y)
        )
    }
}

pub use crate::surface::Surface;

#[pyclass]
#[derive(Debug)]
pub struct Light {
    pub(crate) entity: Entity,
}

#[pymethods]
impl Light {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    #[pyo3(signature = (*args))]
    pub fn position(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        transform_set_position(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn look_at(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        transform_look_at(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn translate(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        transform_translate(self.entity, v).map_err(rt_err)
    }

    pub fn rotate_x(&self, angle: f32) -> PyResult<()> {
        transform_rotate_x(self.entity, angle).map_err(rt_err)
    }

    pub fn rotate_y(&self, angle: f32) -> PyResult<()> {
        transform_rotate_y(self.entity, angle).map_err(rt_err)
    }

    pub fn rotate_z(&self, angle: f32) -> PyResult<()> {
        transform_rotate_z(self.entity, angle).map_err(rt_err)
    }

    /// Rotate by `angle` radians around `axis`.
    #[pyo3(signature = (angle, *axis))]
    pub fn rotate_axis(&self, angle: f32, axis: &Bound<'_, PyTuple>) -> PyResult<()> {
        let axis = extract_vec3(axis)?;
        transform_rotate_axis(self.entity, angle, axis).map_err(rt_err)
    }

    /// Back to the origin with no rotation.
    pub fn reset(&self) -> PyResult<()> {
        transform_reset(self.entity).map_err(rt_err)
    }
}

impl Light {
    fn placed(
        entity: Entity,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
    ) -> PyResult<Self> {
        let light = Self { entity };
        if let Some(position) = position {
            transform_set_position(light.entity, position.into_vec3())
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        }
        if let Some(target) = look_at {
            transform_look_at(light.entity, target.into_vec3())
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        }
        Ok(light)
    }
}

impl Drop for Light {
    fn drop(&mut self) {
        let _ = light_destroy(self.entity);
    }
}

#[pyclass]
#[derive(Debug)]
pub struct Font {
    pub(crate) entity: Entity,
}

#[pymethods]
impl Font {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    /// Query variable font axes.
    ///
    /// Returns a list of `(tag, min, max, default)` tuples.
    pub fn variations(&self) -> PyResult<Vec<(String, f32, f32, f32)>> {
        font_variations(self.entity)
            .map(|axes| {
                axes.into_iter()
                    .map(|a| (a.tag, a.min, a.max, a.default))
                    .collect()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Query font metadata.
    ///
    /// Returns a `(family, style, weight, width, is_variable)` tuple.
    pub fn metadata(&self) -> PyResult<(String, String, f32, f32, bool)> {
        font_metadata(self.entity)
            .map(|m| (m.family, m.style, m.weight, m.width, m.is_variable))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

/// Convert glyph outline groups into per-group lists of Python command tuples.
fn path_commands_to_py(
    py: Python<'_>,
    groups: Vec<Vec<processing_render::render::primitive::text::PathCommand>>,
) -> Vec<Vec<Py<PyAny>>> {
    use processing_render::render::primitive::text::PathCommand;

    let to_py = |cmd: PathCommand| -> Py<PyAny> {
        match cmd {
            PathCommand::MoveTo(x, y) => ("M", x, y).into_pyobject(py).unwrap().into_any().unbind(),
            PathCommand::LineTo(x, y) => ("L", x, y).into_pyobject(py).unwrap().into_any().unbind(),
            PathCommand::QuadTo { cx, cy, x, y } => ("Q", cx, cy, x, y)
                .into_pyobject(py)
                .unwrap()
                .into_any()
                .unbind(),
            PathCommand::CubicTo {
                cx1,
                cy1,
                cx2,
                cy2,
                x,
                y,
            } => ("C", cx1, cy1, cx2, cy2, x, y)
                .into_pyobject(py)
                .unwrap()
                .into_any()
                .unbind(),
            PathCommand::Close => ("Z",).into_pyobject(py).unwrap().into_any().unbind(),
        }
    };

    groups
        .into_iter()
        .map(|group| group.into_iter().map(to_py).collect())
        .collect()
}

#[pyclass]
#[derive(Debug)]
pub struct Image {
    pub(crate) entity: Entity,
    /// Cached `pixels` list populated by `load_pixels()` and written back by
    /// `update_pixels()`, mirroring Processing's `PImage.pixels[]`.
    pixel_cache: Mutex<Option<Py<PyList>>>,
}

impl Image {
    pub(crate) fn wrap(entity: Entity) -> Self {
        Self {
            entity,
            pixel_cache: Mutex::new(None),
        }
    }

    fn format(&self) -> PyResult<TextureFormat> {
        image_format(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Processing's sizes: 0 while loading, -1 after a failed load
    fn dimensions(&self) -> PyResult<(i64, i64)> {
        use processing::prelude::image::LoadStatus;
        match image_load_status(self.entity).map_err(rt_err)? {
            LoadStatus::Failed => Ok((-1, -1)),
            _ => {
                let (w, h) = image_size(self.entity).map_err(rt_err)?;
                Ok((w as i64, h as i64))
            }
        }
    }

    fn size(&self) -> PyResult<(f32, f32)> {
        let (w, h) = image_size(self.entity).map_err(rt_err)?;
        Ok((w as f32, h as f32))
    }
}

/// Anything that can be sampled as an image: an `Image`, a `Webcam`, or an
/// offscreen `Graphics`.
pub(crate) struct ImageRef {
    entity: Entity,
    graphics: Option<Entity>,
}

impl ImageRef {
    /// The entity carrying the image. A `Graphics` source with pending draws is
    /// flushed first, so what it has drawn so far is what gets sampled.
    pub(crate) fn texture(&self) -> PyResult<Entity> {
        if let Some(graphics) = self.graphics {
            graphics_flush_pending(graphics).map_err(rt_err)?;
        }
        Ok(self.entity)
    }
}

impl<'a, 'py> FromPyObject<'a, 'py> for ImageRef {
    type Error = PyErr;

    fn extract(ob: pyo3::Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(img) = ob.extract::<PyRef<Image>>() {
            return Ok(ImageRef {
                entity: img.entity,
                graphics: None,
            });
        }
        // an offscreen Graphics renders into an image; a window has no texture to sample
        if let Ok(g) = ob.extract::<PyRef<Graphics>>() {
            if image_size(g.surface.entity).is_err() {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "a window Graphics cannot be drawn as an image",
                ));
            }
            return Ok(ImageRef {
                entity: g.surface.entity,
                graphics: Some(g.entity),
            });
        }
        #[cfg(feature = "webcam")]
        if let Ok(cam) = ob.extract::<PyRef<crate::webcam::Webcam>>() {
            return Ok(ImageRef {
                entity: cam.image_entity()?,
                graphics: None,
            });
        }
        #[cfg(feature = "video")]
        if let Ok(video) = ob.extract::<PyRef<crate::video::Video>>() {
            return Ok(ImageRef {
                entity: video.image_entity()?,
                graphics: None,
            });
        }
        Err(pyo3::exceptions::PyTypeError::new_err(
            "expected an Image, Graphics, Webcam or Video",
        ))
    }
}

#[pymethods]
impl Image {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    /// Replace the whole image from raw pixel bytes in the image's format
    /// (RGBA, 8 bits per channel for images from `create_image`), tightly
    /// packed, top row first. Accepts anything with the buffer protocol:
    /// `bytes`, `bytearray`, a C-contiguous `uint8` numpy array, ... This is
    /// the fast path for streaming frames in; `pixels`/`update_pixels` go
    /// through Python objects per pixel.
    pub fn update_raw(&self, data: &Bound<'_, PyAny>) -> PyResult<()> {
        let buffer = pyo3::buffer::PyBuffer::<u8>::get(data)?;
        let bytes = buffer.to_vec(data.py())?;
        image_update_raw(self.entity, &bytes).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Applies a `Sampler` to this image, controlling filtering and wrapping.
    ///
    /// ```python
    /// s = Sampler(filter=NEAREST, wrap=REPEAT)
    /// img.sampler(s)
    /// ```
    fn sampler(&self, sampler: &Sampler) -> PyResult<()> {
        image_set_sampler(self.entity, sampler.filter, sampler.wrap_x, sampler.wrap_y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Resize to `width` x `height` pixels. A 0 for either keeps the aspect ratio.
    pub fn resize(&self, width: u32, height: u32) -> PyResult<()> {
        image_resize(
            self.entity,
            Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        )
        .map_err(|error| match error {
            processing::prelude::error::ProcessingError::InvalidArgument(_) => {
                PyValueError::new_err(format!("{error}"))
            }
            error => rt_err(error),
        })
    }

    /// Image width in pixels; 0 while a `request_image()` loads, -1 if it failed.
    #[getter]
    fn width(&self) -> PyResult<i64> {
        self.dimensions().map(|(w, _)| w)
    }

    /// Image height in pixels; 0 while a `request_image()` loads, -1 if it failed.
    #[getter]
    fn height(&self) -> PyResult<i64> {
        self.dimensions().map(|(_, h)| h)
    }

    /// `copy()` returns a new `Image` with the same pixels; with a source and/or
    /// `sx, sy, sw, sh, dx, dy, dw, dh` it copies pixels onto this image.
    #[pyo3(signature = (*args, src_rect=None, dst_rect=None))]
    fn copy(
        &self,
        py: Python<'_>,
        args: &Bound<'_, PyTuple>,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
    ) -> PyResult<Option<Py<Image>>> {
        let (src, rects) = match args.len() {
            0 if src_rect.is_none() && dst_rect.is_none() => {
                let entity = image_copy(self.entity).map_err(rt_err)?;
                return Ok(Some(Py::new(py, Image::wrap(entity))?));
            }
            0 => (None, None),
            1 => (Some(args.get_item(0)?), None),
            8 => (None, Some(args.extract::<[f32; 8]>()?)),
            9 => (
                Some(args.get_item(0)?),
                Some(args.get_slice(1, 9).extract::<[f32; 8]>()?),
            ),
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "copy() takes nothing, src, or sx, sy, sw, sh, dx, dy, dw, dh, or src followed by those eight",
                ));
            }
        };
        copy_into(
            FilterTarget::Image(self.entity),
            self.size()?,
            src,
            rects,
            src_rect,
            dst_rect,
        )?;
        Ok(None)
    }

    /// Composites a source onto this image with a blend mode.
    #[pyo3(signature = (src, mode, *, src_rect=None, dst_rect=None, opacity=1.0))]
    fn blend(
        &self,
        src: &Bound<'_, PyAny>,
        mode: &PyBlendMode,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
        opacity: f32,
    ) -> PyResult<()> {
        blend_into(
            FilterTarget::Image(self.entity),
            self.size()?,
            src,
            mode,
            src_rect,
            dst_rect,
            opacity,
        )
    }

    /// Applies a filter to this image's pixels, like `filter()` does to the canvas.
    #[pyo3(signature = (kind, *args, **kwargs))]
    fn filter(
        &self,
        kind: Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let filter = crate::filter::resolve_filter(&kind, args, kwargs)?;
        FilterTarget::Image(self.entity).apply(filter)
    }

    /// Uses the brightness of `mask` as this image's alpha channel.
    fn mask(&self, mask: &Bound<'_, PyAny>) -> PyResult<()> {
        mask_into(FilterTarget::Image(self.entity), mask)
    }

    /// `get(x, y)` reads one pixel as a `Color`; `get(x, y, w, h)` copies a block into a new `Image`.
    #[pyo3(signature = (x, y, w=None, h=None))]
    fn get(
        &self,
        py: Python<'_>,
        x: i64,
        y: i64,
        w: Option<u32>,
        h: Option<u32>,
    ) -> PyResult<Py<PyAny>> {
        match (w, h) {
            (Some(w), Some(h)) => {
                let entity = image_get_region(self.entity, x, y, w, h)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                Ok(Py::new(py, Image::wrap(entity))?.into_any())
            }
            (None, None) => {
                let p = image_get_pixel(self.entity, x, y)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                let color = crate::color::PyColor(bevy::prelude::Color::Srgba(
                    p.map_or(Srgba::NONE, pixel_to_srgba),
                ));
                Ok(Py::new(py, color)?.into_any())
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "get() takes x, y or x, y, w, h",
            )),
        }
    }

    /// Write a single pixel (Processing `set`); outside the image it is dropped. A `Color` or
    /// hex string is converted to the image's format; plain numbers are stored as given.
    #[pyo3(signature = (x, y, *args))]
    fn set(&self, x: i64, y: i64, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let pixel = pixel_arg(args, self.format()?)?;
        image_update_region(self.entity, x, y, 1, 1, &[pixel])
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The numbers the image stores at a pixel, as `(r, g, b, a)`; a channel its format lacks
    /// is 0, or 1 for alpha.
    fn get_values(&self, x: i64, y: i64) -> PyResult<(f32, f32, f32, f32)> {
        let pixel = image_get_pixel(self.entity, x, y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(stored_tuple(pixel, self.format()?))
    }

    /// Read all pixels into the `pixels` list (Processing `loadPixels`).
    fn load_pixels(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let pixels =
            image_readback(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let list = pixels_to_pylist(py, &pixels)?;
        *self.pixel_cache.lock().unwrap() = Some(list.clone_ref(py));
        Ok(list)
    }

    /// The pixel buffer as a list of `Color` (Processing `pixels[]`). Auto-loads
    /// on first access if `load_pixels()` has not been called.
    #[getter]
    fn pixels(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let cached = self
            .pixel_cache
            .lock()
            .unwrap()
            .as_ref()
            .map(|list| list.clone_ref(py));
        match cached {
            Some(list) => Ok(list),
            None => self.load_pixels(py),
        }
    }

    /// Write the `pixels` list back to the image (Processing `updatePixels`). If
    /// `pixels` is omitted, the cached buffer from `load_pixels()` is used.
    #[pyo3(signature = (pixels=None))]
    fn update_pixels(&self, py: Python<'_>, pixels: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let seq = resolve_pixels_arg(py, pixels, &self.pixel_cache)?;
        let data = pyseq_to_pixels(&seq, self.format()?)?;
        image_update(self.entity, &data).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Copies a source into this image via a GPU blit (a sampling copy that
    /// handles differing size and format). `src` may be another `Image` or a
    /// `Graphics` render target — e.g. render into an offscreen graphics, then
    /// `img.copy_from(g)` to pull the result into a plain, sampleable image.
    fn copy_from(&self, src: &Bound<'_, PyAny>) -> PyResult<()> {
        if let Ok(img) = src.extract::<PyRef<Image>>() {
            image_copy_from(self.entity, img.entity, false).map_err(rt_err)
        } else if let Ok(g) = src.extract::<PyRef<Graphics>>() {
            image_copy_from(self.entity, g.entity, true).map_err(rt_err)
        } else {
            Err(PyValueError::new_err(
                "copy_from() expects an Image or Graphics source",
            ))
        }
    }

    /// Save the image to a PNG file (Processing `save`).
    fn save(&self, filename: &str) -> PyResult<()> {
        let (w, h) =
            image_size(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let pixels =
            image_readback(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let rgba: Vec<u8> = pixels
            .iter()
            .flat_map(|p| Srgba::from(*p).to_u8_array())
            .collect();
        write_png_file(filename, w, h, &rgba)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        let _ = image_destroy(self.entity);
    }
}

#[cfg(feature = "cuda")]
#[pymethods]
impl Image {
    pub fn cuda(&self) -> PyResult<CudaImage> {
        processing_cuda::cuda_export(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(CudaImage::new(self.entity))
    }

    pub fn update_from(&self, obj: &Bound<'_, pyo3::PyAny>) -> PyResult<()> {
        cuda_import_from_interface(self.entity, obj)
    }
}

#[pyclass(unsendable)]
pub struct Geometry {
    pub(crate) entity: Entity,
}

impl Drop for Geometry {
    fn drop(&mut self) {
        let _ = geometry_destroy(self.entity);
    }
}

impl Geometry {
    pub(crate) fn create(kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let topology = match kwargs.and_then(|k| k.get_item("topology").ok().flatten()) {
            Some(t) => {
                let s = t.extract::<String>()?;
                geometry::Topology::parse(&s)
                    .ok_or_else(|| PyValueError::new_err(format!("unknown topology: {s:?}")))?
            }
            None => geometry::Topology::TriangleList,
        };

        let geometry =
            geometry_create(topology).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self { entity: geometry })
    }
}

#[pymethods]
impl Geometry {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    /// Records the drawing inside a `with` block into this geometry, replacing what it held.
    fn __enter__(slf: Bound<'_, Self>) -> PyResult<Bound<'_, Self>> {
        let entity = slf.borrow().entity;
        graphics_begin_geometry(main_graphics(slf.py())?, Some(entity))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(slf)
    }

    #[pyo3(signature = (*_args))]
    fn __exit__(slf: Bound<'_, Self>, _args: &Bound<'_, PyTuple>) -> PyResult<bool> {
        graphics_end_geometry(main_graphics(slf.py())?)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(false)
    }

    #[pyo3(signature = (*args))]
    pub fn color(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let color = extract_color_with_mode(args, &ColorMode::default())?;
        geometry_color(self.entity, color).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn normal(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        geometry_normal(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn vertex(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        geometry_vertex(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn uv(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec2(args)?;
        geometry_uv(self.entity, v.x, v.y).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn index(&self, i: u32) -> PyResult<()> {
        geometry_index(self.entity, i).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (i, *args))]
    pub fn set_vertex(&self, i: u32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        geometry_set_vertex(self.entity, i, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The position of vertex `i`.
    pub fn get_vertex(&self, i: u32) -> PyResult<crate::math::PyVec3> {
        let i = i as usize;
        geometry_get_positions(self.entity, i, i + 1)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?
            .first()
            .map(|&position| crate::math::PyVec3(position.into()))
            .ok_or_else(|| PyIndexError::new_err("vertex index out of range"))
    }

    /// Sets the normal of vertex `i`.
    #[pyo3(signature = (i, *args))]
    pub fn set_normal(&self, i: u32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        geometry_set_normal(self.entity, i, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Sets the color of vertex `i`.
    #[pyo3(signature = (i, *args))]
    pub fn set_color(&self, i: u32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let color = extract_color_with_mode(args, &ColorMode::default())?;
        let color = bevy::color::ColorToComponents::to_vec4(color.to_linear());
        geometry_set_color(self.entity, i, color)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Sets the texture coordinate of vertex `i`.
    #[pyo3(signature = (i, *args))]
    pub fn set_uv(&self, i: u32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec2(args)?;
        geometry_set_uv(self.entity, i, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The width it is scaled from: an SVG's page width, otherwise the width of its vertices.
    #[getter]
    pub fn width(&self) -> PyResult<f32> {
        let size =
            geometry_size(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(size.x)
    }

    /// The height it is scaled from: an SVG's page height, otherwise the height of its vertices.
    #[getter]
    pub fn height(&self) -> PyResult<f32> {
        let size =
            geometry_size(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(size.y)
    }

    /// Makes every vertex white, so the fill alone colors the geometry.
    pub fn clear_colors(&self) -> PyResult<()> {
        geometry_clear_colors(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Sets every normal from the triangles around its vertex.
    pub fn compute_normals(&self) -> PyResult<()> {
        geometry_compute_normals(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn vertex_count(&self) -> PyResult<u32> {
        geometry_vertex_count(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[staticmethod]
    #[pyo3(signature = (radius, sectors=32, stacks=18))]
    pub fn sphere(radius: f32, sectors: u32, stacks: u32) -> PyResult<Self> {
        let entity = geometry_sphere(radius, sectors, stacks)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self { entity })
    }

    #[staticmethod]
    pub fn r#box(width: f32, height: f32, depth: f32) -> PyResult<Self> {
        let entity = geometry_box(width, height, depth)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self { entity })
    }

    /// A point lattice centered at the origin, to seed `create_particles(geometry)`.
    #[staticmethod]
    #[pyo3(signature = (nx, ny, nz, spacing=1.0))]
    pub fn grid(nx: u32, ny: u32, nz: u32, spacing: f32) -> PyResult<Self> {
        let entity = geometry_grid(nx, ny, nz, spacing)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self { entity })
    }
}

#[pyclass(unsendable)]
pub struct Graphics {
    pub(crate) entity: Entity,
    pub surface: Surface,
    #[pyo3(get)]
    pub width: u32,
    #[pyo3(get)]
    pub height: u32,
    /// Cached `pixels` list populated by `load_pixels()` and written back by
    /// `update_pixels()`, mirroring Processing's `pixels[]`.
    pixel_cache: Mutex<Option<Py<PyList>>>,
    /// the caller's geometry while one of theirs is being recorded into
    recording_into: Mutex<Option<Py<Geometry>>>,
}

impl Drop for Graphics {
    fn drop(&mut self) {
        let _ = graphics_destroy(self.entity);
    }
}

impl Graphics {
    fn format(&self) -> PyResult<TextureFormat> {
        graphics_format(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The `mode_3d()` view at the canvas's current size.
    fn view_defaults(&self) -> PyResult<processing_render::graphics::ViewDefaults> {
        graphics_view_defaults(self.entity).map_err(rt_err)
    }

    pub(crate) fn current_color_mode(&self) -> PyResult<ColorMode> {
        graphics_get_color_mode(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Create an offscreen graphics buffer in the already-running app (no window,
    /// no `init`). Backs `create_graphics()` / `new_offscreen()`. The caller must
    /// ensure the app exists (i.e. `size()` was called first).
    pub(crate) fn wrap_offscreen(
        width: u32,
        height: u32,
        texture_format: TextureFormat,
    ) -> PyResult<Self> {
        let surface_entity = surface_create_offscreen(width, height, 1.0, texture_format)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Self::from_surface(surface_entity, width, height, texture_format, None)
    }

    /// Wrap an existing surface entity in a `Graphics` (camera + draw state). The
    /// `glfw_ctx` is `None` for offscreen and secondary windows — the main
    /// surface owns the shared `GlfwContext` that drives every window.
    pub(crate) fn from_surface(
        surface_entity: Entity,
        width: u32,
        height: u32,
        texture_format: TextureFormat,
        glfw_ctx: Option<GlfwContext>,
    ) -> PyResult<Self> {
        let graphics = graphics_create(surface_entity, width, height, texture_format)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Self {
            entity: graphics,
            surface: Surface {
                entity: surface_entity,
                glfw_ctx,
            },
            width,
            height,
            pixel_cache: Mutex::new(None),
            recording_into: Mutex::new(None),
        })
    }

    /// Wrap a secondary window's surface in a `Graphics` (HDR window target). The
    /// window lives on the main surface's shared `GlfwContext`, so this holds no
    /// `glfw_ctx` of its own.
    pub(crate) fn wrap_window(surface_entity: Entity, width: u32, height: u32) -> PyResult<Self> {
        Self::from_surface(
            surface_entity,
            width,
            height,
            TextureFormat::Rgba16Float,
            None,
        )
    }
}

/// The format a constant such as `RGBA16F` names.
pub(crate) fn texture_format(name: &str) -> PyResult<TextureFormat> {
    const FORMATS: [(&str, TextureFormat); 10] = [
        (constants::RGBA8_SRGB, TextureFormat::Rgba8UnormSrgb),
        (constants::RGBA8, TextureFormat::Rgba8Unorm),
        (constants::RGBA16F, TextureFormat::Rgba16Float),
        (constants::RGBA32F, TextureFormat::Rgba32Float),
        (constants::R8, TextureFormat::R8Unorm),
        (constants::RG8, TextureFormat::Rg8Unorm),
        (constants::R16F, TextureFormat::R16Float),
        (constants::RG16F, TextureFormat::Rg16Float),
        (constants::R32F, TextureFormat::R32Float),
        (constants::RG32F, TextureFormat::Rg32Float),
    ];
    FORMATS
        .iter()
        .find(|(constant, _)| name.eq_ignore_ascii_case(constant))
        .map(|(_, format)| *format)
        .ok_or_else(|| {
            PyValueError::new_err(format!(
                "unknown format {name:?}; expected one of RGBA8_SRGB, RGBA8, RGBA16F, RGBA32F, \
                 R8, RG8, R16F, RG16F, R32F, RG32F"
            ))
        })
}

thread_local! {
    /// GLFW and the engine started before the first window, so displays can be read in `setup()`.
    static EARLY_CONTEXT: std::cell::RefCell<Option<GlfwContext>> = const { std::cell::RefCell::new(None) };
}

/// Start GLFW and the engine with no window, and mirror the monitors.
fn start_context(asset_path: &str, log_level: Option<&str>) -> PyResult<GlfwContext> {
    let mut glfw_ctx = GlfwContext::init().map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

    let mut config = Config::new();
    config.set(ConfigKey::AssetRootPath, asset_path.to_string());
    if let Some(level) = log_level {
        config.set(ConfigKey::LogLevel, level.to_string());
    }
    init(config).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    glfw_ctx.sync_monitors();
    Ok(glfw_ctx)
}

/// Start the context ahead of `size()`; the first windowed `Graphics` adopts it.
pub(crate) fn start_early(asset_path: &str, log_level: Option<&str>) -> PyResult<()> {
    if EARLY_CONTEXT.with(|early| early.borrow().is_some()) {
        return Ok(());
    }
    let ctx = start_context(asset_path, log_level)?;
    EARLY_CONTEXT.with(|early| *early.borrow_mut() = Some(ctx));
    Ok(())
}

#[pymethods]
impl Graphics {
    /// Opaque id for this object.
    pub fn id(&self) -> u64 {
        self.entity.to_bits()
    }

    #[new]
    pub fn new(
        width: u32,
        height: u32,
        asset_path: &str,
        log_level: Option<&str>,
        transparent: bool,
    ) -> PyResult<Self> {
        let started = EARLY_CONTEXT.with(|early| early.borrow_mut().take());
        let mut glfw_ctx = match started {
            Some(ctx) => ctx,
            None => start_context(asset_path, log_level)?,
        };
        glfw_ctx
            .open_window(width, height, transparent)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        let surface = glfw_ctx
            .create_surface(width, height, transparent)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        let surface = Surface {
            entity: surface,
            glfw_ctx: Some(glfw_ctx),
        };

        let graphics = graphics_create(surface.entity, width, height, TextureFormat::Rgba16Float)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        // The Window component (applied each frame by the sync loop) otherwise
        // defaults its title; match the GLFW create-time title.
        surface_set_title(surface.entity, "Processing".to_string())
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        Ok(Self {
            entity: graphics,
            surface,
            width,
            height,
            pixel_cache: Mutex::new(None),
            recording_into: Mutex::new(None),
        })
    }

    #[staticmethod]
    #[pyo3(signature = (width, height, asset_path, log_level, hdr=false))]
    pub fn new_offscreen(
        width: u32,
        height: u32,
        asset_path: &str,
        log_level: Option<&str>,
        hdr: bool,
    ) -> PyResult<Self> {
        let mut config = Config::new();
        config.set(ConfigKey::AssetRootPath, asset_path.to_string());
        if let Some(level) = log_level {
            config.set(ConfigKey::LogLevel, level.to_string());
        }
        init(config).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let format = if hdr {
            TextureFormat::Rgba16Float
        } else {
            TextureFormat::Rgba8UnormSrgb
        };
        Self::wrap_offscreen(width, height, format)
    }

    #[getter]
    pub fn focused(&self) -> PyResult<bool> {
        self.surface.focused()
    }

    /// `pixel_density()` reads the density, `pixel_density(d)` sets it.
    #[pyo3(signature = (density=None))]
    pub fn pixel_density(&self, py: Python<'_>, density: Option<f32>) -> PyResult<Py<PyAny>> {
        let offscreen = image_size(self.surface.entity).is_ok();
        match density {
            None if offscreen => Ok(1.0f32.into_pyobject(py)?.into_any().unbind()),
            None => Ok(self
                .surface
                .pixel_density()?
                .into_pyobject(py)?
                .into_any()
                .unbind()),
            Some(d) if offscreen => {
                if d == 1.0 {
                    Ok(py.None())
                } else {
                    Err(PyValueError::new_err(
                        "an offscreen Graphics has a pixel density of 1",
                    ))
                }
            }
            Some(d) => {
                self.surface.set_pixel_density(d)?;
                Ok(py.None())
            }
        }
    }

    #[getter]
    pub fn pixel_width(&self) -> PyResult<u32> {
        self.surface.pixel_width()
    }

    /// 0 for offscreen canvases, which have no window.
    #[getter]
    pub fn window_x(&self) -> i32 {
        self.surface.position().map_or(0, |(x, _)| x)
    }

    #[getter]
    pub fn window_y(&self) -> i32 {
        self.surface.position().map_or(0, |(_, y)| y)
    }

    pub fn window_title(&self, title: &str) -> PyResult<()> {
        self.surface.set_title(title)
    }

    pub fn window_move(&self, x: i32, y: i32) -> PyResult<()> {
        self.surface.set_position(x, y)
    }

    pub fn window_resize(&self, w: u32, h: u32) -> PyResult<()> {
        surface_resize(self.surface.entity, w, h).map_err(rt_err)
    }

    pub fn window_resizable(&self, resizable: bool) -> PyResult<()> {
        self.surface.set_resizable(resizable)
    }

    #[pyo3(signature = (monitor=None))]
    pub fn full_screen(&self, monitor: Option<&crate::monitor::Monitor>) -> PyResult<()> {
        self.surface.set_fullscreen(monitor)
    }

    pub fn window_visible(&self, visible: bool) -> PyResult<()> {
        self.surface.set_visible(visible)
    }

    pub fn window_decorated(&self, decorated: bool) -> PyResult<()> {
        self.surface.set_decorated(decorated)
    }

    pub fn window_always_on_top(&self, on_top: bool) -> PyResult<()> {
        self.surface.set_always_on_top(on_top)
    }

    pub fn window_opacity(&self, opacity: f32) -> PyResult<()> {
        self.surface.set_opacity(opacity)
    }

    pub fn window_iconify(&self) -> PyResult<()> {
        self.surface.iconify()
    }

    pub fn window_restore(&self) -> PyResult<()> {
        self.surface.restore()
    }

    pub fn window_maximize(&self) -> PyResult<()> {
        self.surface.maximize()
    }

    pub fn window_center_on(&self, monitor: &crate::monitor::Monitor) -> PyResult<()> {
        self.surface.center_on(monitor)
    }

    pub fn window_position_on(
        &self,
        monitor: &crate::monitor::Monitor,
        x: i32,
        y: i32,
    ) -> PyResult<()> {
        self.surface.position_on(monitor, x, y)
    }

    #[getter]
    pub fn pixel_height(&self) -> PyResult<u32> {
        self.surface.pixel_height()
    }

    pub fn readback_png(&self) -> PyResult<Vec<u8>> {
        let raw = graphics_readback_raw(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        // png-ify our raw data, for srgb formats we're already good
        let rgba_bytes = match raw.format {
            TextureFormat::Rgba8UnormSrgb => raw.bytes,
            _ => {
                let pixels = graphics_readback(self.entity)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                pixels
                    .iter()
                    .flat_map(|pixel| Srgba::from(*pixel).to_u8_array())
                    .collect()
            }
        };

        let mut png_buf: Vec<u8> = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png_buf, raw.width, raw.height);
            // todo: infer these from the texture format instead of hardcoding
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
            let mut writer = encoder
                .write_header()
                .map_err(|e| PyRuntimeError::new_err(format!("PNG header: {e}")))?;
            writer
                .write_image_data(&rgba_bytes)
                .map_err(|e| PyRuntimeError::new_err(format!("PNG write: {e}")))?;
        }

        Ok(png_buf)
    }

    /// Save the current canvas to a PNG file (Processing `save`).
    pub fn save(&self, filename: &str) -> PyResult<()> {
        let raw = graphics_readback_raw(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let rgba = match raw.format {
            TextureFormat::Rgba8UnormSrgb => raw.bytes,
            _ => {
                let pixels = graphics_readback(self.entity)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                pixels
                    .iter()
                    .flat_map(|pixel| Srgba::from(*pixel).to_u8_array())
                    .collect()
            }
        };
        write_png_file(filename, raw.width, raw.height, &rgba)
    }

    /// `get(x, y)` reads one pixel as a `Color`; `get(x, y, w, h)` copies a block into a new `Image`.
    #[pyo3(signature = (x, y, w=None, h=None))]
    pub fn get(
        &self,
        py: Python<'_>,
        x: i64,
        y: i64,
        w: Option<u32>,
        h: Option<u32>,
    ) -> PyResult<Py<PyAny>> {
        match (w, h) {
            (Some(w), Some(h)) => {
                let entity = graphics_get_region(self.entity, x, y, w, h)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                Ok(Py::new(py, Image::wrap(entity))?.into_any())
            }
            (None, None) => {
                let p = graphics_get_pixel(self.entity, x, y)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                let color = crate::color::PyColor(bevy::prelude::Color::Srgba(
                    p.map_or(Srgba::NONE, pixel_to_srgba),
                ));
                Ok(Py::new(py, color)?.into_any())
            }
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "get() takes x, y or x, y, w, h",
            )),
        }
    }

    /// Write a single pixel (Processing `set`); outside the canvas it is dropped. A `Color` or
    /// hex string is converted to the canvas's format; plain numbers are stored as given.
    #[pyo3(signature = (x, y, *args))]
    pub fn set(&self, x: i64, y: i64, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let pixel = pixel_arg(args, self.format()?)?;
        graphics_set_pixel(self.entity, x, y, pixel)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The numbers the canvas stores at a pixel, as `(r, g, b, a)`.
    pub fn get_values(&self, x: i64, y: i64) -> PyResult<(f32, f32, f32, f32)> {
        let pixel = graphics_get_pixel(self.entity, x, y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(stored_tuple(pixel, self.format()?))
    }

    /// Read all pixels into the `pixels` list (Processing `loadPixels`).
    pub fn load_pixels(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let pixels =
            graphics_readback(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let list = pixels_to_pylist(py, &pixels)?;
        *self.pixel_cache.lock().unwrap() = Some(list.clone_ref(py));
        Ok(list)
    }

    /// The pixel buffer as a list of `Color` (Processing `pixels[]`). Auto-loads
    /// on first access if `load_pixels()` has not been called.
    #[getter]
    pub fn pixels(&self, py: Python<'_>) -> PyResult<Py<PyList>> {
        let cached = self
            .pixel_cache
            .lock()
            .unwrap()
            .as_ref()
            .map(|list| list.clone_ref(py));
        match cached {
            Some(list) => Ok(list),
            None => self.load_pixels(py),
        }
    }

    /// Write the `pixels` list back to the canvas (Processing `updatePixels`).
    /// If `pixels` is omitted, the cached buffer from `load_pixels()` is used.
    #[pyo3(signature = (pixels=None))]
    pub fn update_pixels(&self, py: Python<'_>, pixels: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let seq = resolve_pixels_arg(py, pixels, &self.pixel_cache)?;
        let data = pyseq_to_pixels(&seq, self.format()?)?;
        graphics_update(self.entity, &data).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (kind, *args, **kwargs))]
    pub fn filter(
        &self,
        kind: Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let filter = crate::filter::resolve_filter(&kind, args, kwargs)?;
        graphics_apply_filter(self.entity, filter)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn color(&self, args: &Bound<'_, PyTuple>) -> PyResult<crate::color::PyColor> {
        extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )
        .map(crate::color::PyColor::from)
    }

    pub fn red(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::red(color.into_color(py, &mode)?, &mode))
    }

    pub fn green(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::green(color.into_color(py, &mode)?, &mode))
    }

    pub fn blue(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::blue(color.into_color(py, &mode)?, &mode))
    }

    pub fn alpha(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::alpha(color.into_color(py, &mode)?, &mode))
    }

    pub fn hue(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::hue(color.into_color(py, &mode)?, &mode))
    }

    pub fn saturation(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::saturation(
            color.into_color(py, &mode)?,
            &mode,
        ))
    }

    pub fn brightness(&self, py: Python<'_>, color: crate::color::ColorLike) -> PyResult<f32> {
        let mode = self.current_color_mode()?;
        Ok(crate::color::brightness(
            color.into_color(py, &mode)?,
            &mode,
        ))
    }

    pub fn lerp_color(
        &self,
        py: Python<'_>,
        from: crate::color::ColorLike,
        to: crate::color::ColorLike,
        amount: f32,
    ) -> PyResult<crate::color::PyColor> {
        let mode = self.current_color_mode()?;
        let color = crate::color::lerp_color(
            from.into_color(py, &mode)?,
            to.into_color(py, &mode)?,
            amount,
            &mode,
        );
        Ok(color.into())
    }

    /// `ARROW`, `CROSS`, `HAND`, `MOVE`, `TEXT` or `WAIT`. Also shows a hidden cursor.
    #[pyo3(signature = (kind=constants::ARROW))]
    pub fn cursor(&self, kind: &str) -> PyResult<()> {
        use bevy::window::SystemCursorIcon;
        let icon = match kind {
            constants::ARROW => SystemCursorIcon::Default,
            constants::CROSS => SystemCursorIcon::Crosshair,
            constants::HAND => SystemCursorIcon::Pointer,
            constants::MOVE => SystemCursorIcon::Move,
            constants::TEXT => SystemCursorIcon::Text,
            constants::WAIT => SystemCursorIcon::Wait,
            _ => return Err(PyValueError::new_err(format!("unknown cursor: {kind:?}"))),
        };
        input_set_cursor_visible(self.surface.entity, true)
            .and_then(|_| input_set_cursor_icon(self.surface.entity, icon))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_cursor(&self) -> PyResult<()> {
        input_set_cursor_visible(self.surface.entity, false)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// A color (same arguments as `fill()`), or an `Image`, `Graphics` or
    /// `Webcam` stretched over the canvas.
    #[pyo3(signature = (*args))]
    pub fn background(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        if args.len() == 1
            && let Ok(image) = args.get_item(0)?.extract::<ImageRef>()
        {
            return graphics_record_command(
                self.entity,
                DrawCommand::BackgroundImage(image.texture()?),
            )
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")));
        }
        let color = extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )?;
        graphics_record_command(self.entity, DrawCommand::BackgroundColor(color))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn clear(&self) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::BackgroundColor(bevy::prelude::Color::NONE),
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn fill(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        if args.len() == 1
            && let Ok(buf) = args.get_item(0)?.extract::<PyRef<crate::compute::Buffer>>()
        {
            return graphics_record_command(self.entity, DrawCommand::FillBuffer(buf.entity))
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")));
        }
        let color = extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )?;
        graphics_record_command(self.entity, DrawCommand::Fill(color))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_fill(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::NoFill)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn stroke(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let color = extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )?;
        graphics_record_command(self.entity, DrawCommand::StrokeColor(color))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_stroke(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::NoStroke)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn stroke_weight(&self, weight: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::StrokeWeight(weight))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn rect_mode(&self, mode: &str) -> PyResult<()> {
        let mode = ShapeMode::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown rect mode: {mode:?}")))?;
        graphics_record_command(self.entity, DrawCommand::RectMode(mode))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn ellipse_mode(&self, mode: &str) -> PyResult<()> {
        let mode = ShapeMode::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown ellipse mode: {mode:?}")))?;
        graphics_record_command(self.entity, DrawCommand::EllipseMode(mode))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn stroke_cap(&self, cap: &str) -> PyResult<()> {
        let cap = StrokeCapMode::parse(cap)
            .ok_or_else(|| PyValueError::new_err(format!("unknown stroke cap: {cap:?}")))?;
        graphics_record_command(self.entity, DrawCommand::StrokeCap(cap))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn stroke_join(&self, join: &str) -> PyResult<()> {
        let join = StrokeJoinMode::parse(join)
            .ok_or_else(|| PyValueError::new_err(format!("unknown stroke join: {join:?}")))?;
        graphics_record_command(self.entity, DrawCommand::StrokeJoin(join))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Draws a rectangle. Accepts `(x, y, w, h)`, `(x, y, w, h, radius)` for a
    /// uniform corner radius, or `(x, y, w, h, tl, tr, br, bl)` for per-corner
    /// radii — matching Processing's `rect()` overloads.
    #[pyo3(signature = (*args))]
    pub fn rect(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let (x, y, w, h, tl, tr, br, bl) = match args.len() {
            4 => {
                let x = args.get_item(0)?.extract()?;
                let y = args.get_item(1)?.extract()?;
                let w = args.get_item(2)?.extract()?;
                let h = args.get_item(3)?.extract()?;
                (x, y, w, h, 0.0, 0.0, 0.0, 0.0)
            }
            5 => {
                let x = args.get_item(0)?.extract()?;
                let y = args.get_item(1)?.extract()?;
                let w = args.get_item(2)?.extract()?;
                let h = args.get_item(3)?.extract()?;
                let r = args.get_item(4)?.extract()?;
                (x, y, w, h, r, r, r, r)
            }
            8 => {
                let x = args.get_item(0)?.extract()?;
                let y = args.get_item(1)?.extract()?;
                let w = args.get_item(2)?.extract()?;
                let h = args.get_item(3)?.extract()?;
                let tl = args.get_item(4)?.extract()?;
                let tr = args.get_item(5)?.extract()?;
                let br = args.get_item(6)?.extract()?;
                let bl = args.get_item(7)?.extract()?;
                (x, y, w, h, tl, tr, br, bl)
            }
            n => {
                return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                    "rect() takes 4, 5, or 8 arguments ({n} given)"
                )));
            }
        };
        graphics_record_command(
            self.entity,
            DrawCommand::Rect {
                x,
                y,
                w,
                h,
                radii: [tl, tr, br, bl],
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn ellipse(&self, cx: f32, cy: f32, w: f32, h: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Ellipse { cx, cy, w, h })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn circle(&self, cx: f32, cy: f32, d: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Ellipse { cx, cy, w: d, h: d })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `line(x1, y1, x2, y2)`, or in 3D `line(x1, y1, z1, x2, y2, z2)`.
    #[pyo3(signature = (x1, y1, x2, y2, *args))]
    pub fn line(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        let rest: Vec<f32> = args.extract()?;
        let (from, to) = match rest[..] {
            [] => (Vec3::new(x1, y1, 0.0), Vec3::new(x2, y2, 0.0)),
            // six numbers read as two points
            [a, b] => (Vec3::new(x1, y1, x2), Vec3::new(y2, a, b)),
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "line() takes 4 numbers, or 6 in 3D",
                ));
            }
        };
        graphics_record_command(self.entity, DrawCommand::Line { from, to })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn triangle(&self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Triangle {
                x1,
                y1,
                x2,
                y2,
                x3,
                y3,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn quad(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Quad {
                x1,
                y1,
                x2,
                y2,
                x3,
                y3,
                x4,
                y4,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (x, y, z=0.0))]
    pub fn point(&self, x: f32, y: f32, z: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Point {
                at: Vec3::new(x, y, z),
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn square(&self, x: f32, y: f32, s: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Rect {
                x,
                y,
                w: s,
                h: s,
                radii: [0.0; 4],
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn arc(
        &self,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        start: f32,
        stop: f32,
        mode: Option<&str>,
    ) -> PyResult<()> {
        let mode = match mode {
            Some(mode) => ArcMode::parse(mode)
                .ok_or_else(|| PyValueError::new_err(format!("unknown arc mode: {mode:?}")))?,
            None => ArcMode::default(),
        };
        graphics_record_command(
            self.entity,
            DrawCommand::Arc {
                cx,
                cy,
                w,
                h,
                start,
                stop,
                mode,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bezier(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Bezier {
                x1,
                y1,
                x2,
                y2,
                x3,
                y3,
                x4,
                y4,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn curve(
        &self,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Curve {
                x1,
                y1,
                x2,
                y2,
                x3,
                y3,
                x4,
                y4,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn begin_shape(&self, kind: &str) -> PyResult<()> {
        let kind = ShapeKind::parse(kind)
            .ok_or_else(|| PyValueError::new_err(format!("unknown shape kind: {kind:?}")))?;
        graphics_record_command(self.entity, DrawCommand::BeginShape { kind })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn end_shape(&self, close: bool) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::EndShape { close })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `vertex(x, y)`, `vertex(x, y, z)`, `vertex(x, y, u, v)` or `vertex(x, y, z, u, v)`.
    #[pyo3(signature = (x, y, *args))]
    pub fn vertex(&self, x: f32, y: f32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let rest: Vec<f32> = args.extract()?;
        let (position, uv) = match rest[..] {
            [] => (Vec3::new(x, y, 0.0), None),
            [z] => (Vec3::new(x, y, z), None),
            [u, v] => (Vec3::new(x, y, 0.0), Some(Vec2::new(u, v))),
            [z, u, v] => (Vec3::new(x, y, z), Some(Vec2::new(u, v))),
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "vertex() takes x, y or x, y, z, optionally followed by u, v",
                ));
            }
        };
        graphics_record_command(self.entity, DrawCommand::ShapeVertex { position, uv })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// The normal of the vertices that follow in the current shape.
    #[pyo3(signature = (*args))]
    pub fn normal(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let normal = extract_vec3(args)?;
        graphics_record_command(self.entity, DrawCommand::ShapeNormal(normal))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Changes a renderer setting (Processing `hint`).
    pub fn hint(&self, which: &str) -> PyResult<()> {
        use processing::prelude::constants as consts;
        let is = |name: &str| which.eq_ignore_ascii_case(name);
        let command = match () {
            _ if is(consts::ENABLE_STROKE_PERSPECTIVE) => DrawCommand::StrokePerspective(true),
            _ if is(consts::DISABLE_STROKE_PERSPECTIVE) => DrawCommand::StrokePerspective(false),
            _ if is(consts::ENABLE_DEPTH_SORT) => DrawCommand::DepthSort(true),
            _ if is(consts::DISABLE_DEPTH_SORT) => DrawCommand::DepthSort(false),
            _ if is(consts::ENABLE_DEPTH_TEST) => return self.depth_test(true),
            _ if is(consts::DISABLE_DEPTH_TEST) => return self.depth_test(false),
            _ if is(consts::ENABLE_DEPTH_MASK) => return self.depth_write(true),
            _ if is(consts::DISABLE_DEPTH_MASK) => return self.depth_write(false),
            _ => {
                return Err(PyValueError::new_err(format!(
                    "unsupported hint: {which:?}"
                )));
            }
        };
        graphics_record_command(self.entity, command)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Whether the translucent shapes that follow are drawn back to front, whatever their order.
    #[pyo3(signature = (value=true, /))]
    pub fn depth_sort(&self, value: bool) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::DepthSort(value))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Whether the shapes that follow are hidden by what is in front of them.
    #[pyo3(signature = (value=true, /))]
    pub fn depth_test(&self, value: bool) -> PyResult<()> {
        graphics_depth_test(self.entity, value).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Whether the shapes that follow hide what is drawn behind them afterwards.
    #[pyo3(signature = (value=true, /))]
    pub fn depth_write(&self, value: bool) -> PyResult<()> {
        graphics_depth_write(self.entity, value)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// How tightly `curve()` and `curve_vertex()` fit their points: 0 is the default curve, 1 straight lines.
    pub fn curve_tightness(&self, tightness: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::CurveTightness(tightness))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `IMAGE` reads `vertex()` texture coordinates in pixels of the texture, `NORMAL` from 0 to 1.
    pub fn texture_mode(&self, mode: &str) -> PyResult<()> {
        let mode = processing::prelude::TextureMode::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown texture mode: {mode:?}")))?;
        graphics_record_command(self.entity, DrawCommand::TextureMode(mode))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Two control points and an end point: six numbers, or nine in 3D (`x, y, z` each).
    #[pyo3(signature = (cx1, cy1, cx2, cy2, x, y, *args))]
    #[allow(clippy::too_many_arguments)]
    pub fn bezier_vertex(
        &self,
        cx1: f32,
        cy1: f32,
        cx2: f32,
        cy2: f32,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        let rest: Vec<f32> = args.extract()?;
        let [c1, c2, to] = match rest[..] {
            [] => [
                Vec3::new(cx1, cy1, 0.0),
                Vec3::new(cx2, cy2, 0.0),
                Vec3::new(x, y, 0.0),
            ],
            // nine numbers read as three points
            [a, b, c] => [
                Vec3::new(cx1, cy1, cx2),
                Vec3::new(cy2, x, y),
                Vec3::new(a, b, c),
            ],
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "bezier_vertex() takes 6 numbers, or 9 in 3D",
                ));
            }
        };
        graphics_record_command(self.entity, DrawCommand::ShapeBezierVertex { c1, c2, to })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// A control point and an end point: four numbers, or six in 3D (`x, y, z` each).
    #[pyo3(signature = (cx, cy, x, y, *args))]
    pub fn quadratic_vertex(
        &self,
        cx: f32,
        cy: f32,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        let rest: Vec<f32> = args.extract()?;
        let [c, to] = match rest[..] {
            [] => [Vec3::new(cx, cy, 0.0), Vec3::new(x, y, 0.0)],
            // six numbers read as two points
            [a, b] => [Vec3::new(cx, cy, x), Vec3::new(y, a, b)],
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "quadratic_vertex() takes 4 numbers, or 6 in 3D",
                ));
            }
        };
        graphics_record_command(self.entity, DrawCommand::ShapeQuadraticVertex { c, to })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (x, y, z=0.0))]
    pub fn curve_vertex(&self, x: f32, y: f32, z: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::ShapeCurveVertex {
                to: Vec3::new(x, y, z),
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn begin_contour(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::BeginContour)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn end_contour(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::EndContour)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    // --- Font ---

    /// `size` is the text size `text_font(font)` sets along with the font.
    #[pyo3(signature = (path, size=None))]
    pub fn load_font(&self, path: &str, size: Option<f32>) -> PyResult<Font> {
        font_load(path, size)
            .map(|entity| Font { entity })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `size` is the text size `text_font(font)` sets along with the font.
    #[pyo3(signature = (name, size=None))]
    pub fn create_font(&self, name: &str, size: Option<f32>) -> PyResult<Font> {
        font_create(name, size)
            .map(|entity| Font { entity })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn list_fonts(&self) -> PyResult<Vec<String>> {
        font_list().map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `font` is a `Font` or a family name; `None` restores the default font.
    #[pyo3(signature = (font=None, size=None))]
    pub fn text_font(&self, font: Option<&Bound<'_, PyAny>>, size: Option<f32>) -> PyResult<()> {
        let result = match font {
            None => graphics_text_font(self.entity, None),
            Some(font) => {
                if let Ok(name) = font.extract::<String>() {
                    graphics_text_font_family(self.entity, &name)
                } else {
                    let font = font.cast::<Font>().map_err(|_| {
                        pyo3::exceptions::PyTypeError::new_err(
                            "text_font() expects a Font or a font name",
                        )
                    })?;
                    graphics_text_font(self.entity, Some(font.borrow().entity))
                }
            }
        };
        result.map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        match size {
            Some(size) => self.text_size(Some(size)).map(|_| ()),
            None => Ok(()),
        }
    }

    // --- Text ---

    /// Draws text in the fill color; `stroke_weight` also outlines it in the stroke color.
    #[pyo3(signature = (content, x, y, *args, max_w=None, max_h=None, stroke_weight=None))]
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &self,
        content: &str,
        x: f32,
        y: f32,
        args: &Bound<'_, pyo3::types::PyTuple>,
        max_w: Option<f32>,
        max_h: Option<f32>,
        stroke_weight: Option<f32>,
    ) -> PyResult<()> {
        // text(content, x, y) or text(content, x, y, z) or text(content, x, y, max_w, max_h)
        let (z, mw, mh) = match args.len() {
            0 => (0.0, max_w, max_h),
            1 => {
                let z: f32 = args.get_item(0)?.extract()?;
                (z, max_w, max_h)
            }
            2 => {
                let w: f32 = args.get_item(0)?.extract()?;
                let h: f32 = args.get_item(1)?.extract()?;
                (0.0, Some(w), Some(h))
            }
            3 => {
                let z: f32 = args.get_item(0)?.extract()?;
                let w: f32 = args.get_item(1)?.extract()?;
                let h: f32 = args.get_item(2)?.extract()?;
                (z, Some(w), Some(h))
            }
            _ => {
                return Err(PyRuntimeError::new_err(
                    "text() takes 3-6 positional arguments",
                ));
            }
        };
        graphics_record_command(
            self.entity,
            DrawCommand::Text {
                content: content.to_string(),
                x,
                y,
                z,
                max_w: mw,
                max_h: mh,
                stroke_weight,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_style(&self, style: &str) -> PyResult<()> {
        use processing::prelude::TextStyle;
        let style = TextStyle::parse(style)
            .ok_or_else(|| PyValueError::new_err(format!("unknown text style: {style:?}")))?;
        graphics_text_style(self.entity, style as u8)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (content, x, y, max_w=None, max_h=None))]
    pub fn text_bounds(
        &self,
        content: &str,
        x: f32,
        y: f32,
        max_w: Option<f32>,
        max_h: Option<f32>,
    ) -> PyResult<(f32, f32, f32, f32)> {
        graphics_text_bounds(self.entity, content, x, y, max_w, max_h)
            .map(|b| (b[0], b[1], b[2], b[3]))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_weight(&self, weight: f32) -> PyResult<()> {
        graphics_text_weight(self.entity, weight)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_variation(&self, tag: &str, value: f32) -> PyResult<()> {
        graphics_text_variation(self.entity, tag, value)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn clear_text_variations(&self) -> PyResult<()> {
        graphics_clear_text_variations(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Enable/configure an OpenType font feature.
    /// text_feature("smcp")          -> enable (value=1)
    /// text_feature("smcp", True)    -> enable (value=1)
    /// text_feature("smcp", False)   -> disable (value=0)
    /// text_feature("salt", 3)       -> select alternate 3
    #[pyo3(signature = (tag, value=None))]
    pub fn text_feature(&self, tag: &str, value: Option<&Bound<'_, PyAny>>) -> PyResult<()> {
        let v: u16 = match value {
            None => 1,
            Some(val) => {
                if let Ok(b) = val.extract::<bool>() {
                    if b { 1 } else { 0 }
                } else if let Ok(i) = val.extract::<u16>() {
                    i
                } else {
                    return Err(PyRuntimeError::new_err(
                        "text_feature value must be bool or int",
                    ));
                }
            }
        };
        graphics_text_feature(self.entity, tag, v)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_text_feature(&self, tag: &str) -> PyResult<()> {
        graphics_no_text_feature(self.entity, tag)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn clear_text_features(&self) -> PyResult<()> {
        graphics_clear_text_features(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Extract glyph outlines as path commands (one list per glyph).
    /// Each command is a tuple: ("M", x, y), ("L", x, y), ("Q", cx, cy, x, y),
    /// ("C", cx1, cy1, cx2, cy2, x, y), or ("Z",).
    pub fn text_to_paths(&self, content: &str, x: f32, y: f32) -> PyResult<Vec<Vec<Py<PyAny>>>> {
        let paths = graphics_text_to_paths(self.entity, content, x, y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Python::attach(|py| Ok(path_commands_to_py(py, paths)))
    }

    /// Extract glyph outlines as per-contour path commands.
    /// Each contour (MoveTo...Close sequence) is a separate list.
    /// Commands use the same tuple shapes as `text_to_paths`.
    pub fn text_to_contours(&self, content: &str, x: f32, y: f32) -> PyResult<Vec<Vec<Py<PyAny>>>> {
        let contours = graphics_text_to_contours(self.entity, content, x, y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Python::attach(|py| Ok(path_commands_to_py(py, contours)))
    }

    /// Sample points along text outlines.
    /// Returns list of [x, y] points.
    #[pyo3(signature = (content, x, y, sample_factor=None))]
    pub fn text_to_points(
        &self,
        content: &str,
        x: f32,
        y: f32,
        sample_factor: Option<f32>,
    ) -> PyResult<Vec<[f32; 2]>> {
        graphics_text_to_points(self.entity, content, x, y, sample_factor)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Generate a 3D extruded mesh from text outlines.
    pub fn text_to_model(&self, content: &str, x: f32, y: f32, depth: f32) -> PyResult<Geometry> {
        let mesh = graphics_text_to_model(self.entity, content, x, y, depth)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let entity =
            geometry_create_from_mesh(mesh).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Geometry { entity })
    }

    /// Set per-glyph colors for the next text() call.
    ///
    /// `colors` is a list of color objects (as built by `color(...)`); they are
    /// cycled across the glyphs of the next `text()` call.
    pub fn text_glyph_colors(&self, colors: Vec<PyRef<crate::color::PyColor>>) -> PyResult<()> {
        let colors: Vec<bevy::color::Color> = colors.iter().map(|c| c.0).collect();
        graphics_text_glyph_colors(self.entity, colors)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Sets the text size; with no argument, returns the current one.
    #[pyo3(signature = (size=None))]
    pub fn text_size(&self, size: Option<f32>) -> PyResult<Option<f32>> {
        match size {
            Some(size) => {
                graphics_record_command(self.entity, DrawCommand::TextSize(size)).map(|_| None)
            }
            None => graphics_text_size(self.entity).map(Some),
        }
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (h, v=None))]
    pub fn text_align(&self, h: &str, v: Option<&str>) -> PyResult<()> {
        use processing::prelude::{TextAlignH, TextAlignV};
        let h = TextAlignH::parse(h).ok_or_else(|| {
            PyValueError::new_err(format!("unknown horizontal text align: {h:?}"))
        })?;
        let v = match v {
            Some(v) => TextAlignV::parse(v).ok_or_else(|| {
                PyValueError::new_err(format!("unknown vertical text align: {v:?}"))
            })?,
            None => TextAlignV::default(),
        };
        graphics_record_command(self.entity, DrawCommand::TextAlign { h, v })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_leading(&self, leading: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::TextLeading(leading))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_wrap(&self, mode: &str) -> PyResult<()> {
        use processing::prelude::TextWrapMode;
        let mode = TextWrapMode::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown text wrap mode: {mode:?}")))?;
        graphics_record_command(self.entity, DrawCommand::TextWrap(mode))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Number of lines `content` wraps to.
    pub fn text_line_count(&self, content: &str) -> PyResult<usize> {
        graphics_text_line_count(self.entity, content)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Per-line info as a list of `(text, (x, y, w, h))` tuples.
    #[pyo3(signature = (content, x, y, max_w=None, max_h=None))]
    pub fn text_lines(
        &self,
        content: &str,
        x: f32,
        y: f32,
        max_w: Option<f32>,
        max_h: Option<f32>,
    ) -> PyResult<Vec<(String, (f32, f32, f32, f32))>> {
        graphics_text_lines(self.entity, content, x, y, max_w, max_h)
            .map(|lines| {
                lines
                    .into_iter()
                    .map(|li| (li.text, (li.rect[0], li.rect[1], li.rect[2], li.rect[3])))
                    .collect()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Per-glyph bounding rects as a list of `(x, y, w, h)` tuples.
    #[pyo3(signature = (content, x, y, max_w=None, max_h=None))]
    pub fn text_glyph_rects(
        &self,
        content: &str,
        x: f32,
        y: f32,
        max_w: Option<f32>,
        max_h: Option<f32>,
    ) -> PyResult<Vec<(f32, f32, f32, f32)>> {
        graphics_text_glyph_rects(self.entity, content, x, y, max_w, max_h)
            .map(|glyphs| {
                glyphs
                    .into_iter()
                    .map(|g| (g.rect[0], g.rect[1], g.rect[2], g.rect[3]))
                    .collect()
            })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_width(&self, content: &str) -> PyResult<f32> {
        graphics_text_width(self.entity, content)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_ascent(&self) -> PyResult<f32> {
        graphics_text_ascent(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn text_descent(&self) -> PyResult<f32> {
        graphics_text_descent(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Loads an image from a file and returns an Image object.
    ///
    /// The path is relative to the sketch's assets directory.
    ///
    /// `file` may be a URL; `extension` names the format when the path does not.
    /// `format` stores it as `RGBA8_SRGB`, `RGBA8`, `RGBA16F` or `RGBA32F` instead of as its file does.
    #[pyo3(signature = (file, extension=None, *, format=None))]
    pub fn load_image(
        &self,
        file: &str,
        extension: Option<&str>,
        format: Option<&str>,
    ) -> PyResult<Image> {
        let format = format.map(texture_format).transpose()?;
        match image_load(file, extension, format) {
            Ok(image) => Ok(Image::wrap(image)),
            Err(e) => Err(PyRuntimeError::new_err(format!("{e}"))),
        }
    }

    /// Starts loading an image and returns it at once; its `width` is 0 until it is ready.
    #[pyo3(signature = (file, extension=None, *, format=None))]
    pub fn request_image(
        &self,
        file: &str,
        extension: Option<&str>,
        format: Option<&str>,
    ) -> PyResult<Image> {
        let format = format.map(texture_format).transpose()?;
        image_request(file, extension, format)
            .map(Image::wrap)
            .map_err(rt_err)
    }

    /// Draws an image to the screen.
    ///
    /// Optional `d_width` and `d_height` resize the image on screen. If omitted,
    /// the image's original dimensions are used.
    ///
    /// Optional `sx`, `sy`, `s_width`, and `s_height` define a sub-region
    /// of the source image to draw, specified in pixels.
    ///
    /// Affected by `image_mode()`, `tint()`, and the current transform.
    #[pyo3(signature = (source, dx, dy, d_width=None, d_height=None, sx=None, sy=None, s_width=None, s_height=None))]
    pub fn image(
        &self,
        source: ImageRef,
        dx: f32,
        dy: f32,
        d_width: Option<f32>,
        d_height: Option<f32>,
        sx: Option<f32>,
        sy: Option<f32>,
        s_width: Option<f32>,
        s_height: Option<f32>,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Image {
                entity: source.texture()?,
                dx,
                dy,
                d_width,
                d_height,
                sx,
                sy,
                s_width,
                s_height,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Sets a tint color applied when drawing images.
    ///
    /// Accepts the same color arguments as `fill()`. The tint is multiplied
    /// with the image's pixel colors. Use `no_tint()` to remove.
    #[pyo3(signature = (*args))]
    pub fn tint(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let color = extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )?;
        graphics_record_command(self.entity, DrawCommand::Tint(color))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Removes the current tint color so images draw without color modification.
    pub fn no_tint(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::NoTint)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Changes how image position arguments are interpreted.
    ///
    /// - `CORNER` (default) — `dx`, `dy` is the top-left corner.
    /// - `CORNERS` — `dx`, `dy` and `d_width`, `d_height` are opposite corners.
    /// - `CENTER` — `dx`, `dy` is the center of the image.
    pub fn image_mode(&self, mode: &str) -> PyResult<()> {
        let mode = ShapeMode::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown image mode: {mode:?}")))?;
        graphics_record_command(self.entity, DrawCommand::ImageMode(mode))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (width, height, *, format=constants::RGBA8_SRGB))]
    pub fn create_image(&self, width: u32, height: u32, format: &str) -> PyResult<Image> {
        let format = texture_format(format)?;
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let pixel = processing_render::image::pixel_size(format)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let data = vec![0u8; (width * height) as usize * pixel];
        let entity = image_create(size, data, format)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Image::wrap(entity))
    }

    pub fn push_matrix(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PushMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn pop_matrix(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PopMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn reset_matrix(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::ResetMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn push_style(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PushStyle)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn pop_style(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PopStyle)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn push(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PushStyle)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        graphics_record_command(self.entity, DrawCommand::PushMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn pop(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::PopStyle)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        graphics_record_command(self.entity, DrawCommand::PopMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn translate(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = if args.len() == 3 {
            extract_vec3(args)?
        } else {
            extract_vec2(args)?.extend(0.0)
        };
        graphics_record_command(self.entity, DrawCommand::Translate(v))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn rotate(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Rotate {
                angle,
                axis: Vec3::Z,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn rotate_x(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Rotate {
                angle,
                axis: Vec3::X,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn rotate_y(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Rotate {
                angle,
                axis: Vec3::Y,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn rotate_z(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Rotate {
                angle,
                axis: Vec3::Z,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (angle, *args))]
    pub fn rotate_axis(&self, angle: f32, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let axis = extract_vec3(args)?;
        graphics_record_command(self.entity, DrawCommand::Rotate { angle, axis })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Multiply the current matrix by another (Processing `applyMatrix`).
    /// Accepts 6 values (2D affine) or 16 values (3D, row-major).
    #[pyo3(signature = (*args))]
    pub fn apply_matrix(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let affine = affine_from_matrix_args(args)?;
        graphics_record_command(self.entity, DrawCommand::ApplyMatrix(affine))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Replace the current matrix (Processing `setMatrix`).
    /// Accepts 6 values (2D affine) or 16 values (3D, row-major).
    #[pyo3(signature = (*args))]
    pub fn set_matrix(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let affine = affine_from_matrix_args(args)?;
        graphics_record_command(self.entity, DrawCommand::ResetMatrix)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        graphics_record_command(self.entity, DrawCommand::ApplyMatrix(affine))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Return the current transformation matrix as 16 floats in row-major order.
    pub fn get_matrix(&self) -> PyResult<[f32; 16]> {
        let m = graphics_get_matrix(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(m.transpose().to_cols_array())
    }

    /// Screen-space x of a model-space coordinate (Processing `screenX`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn screen_x(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_screen_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.x)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Screen-space y of a model-space coordinate (Processing `screenY`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn screen_y(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_screen_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Screen-space depth of a model-space coordinate (Processing `screenZ`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn screen_z(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_screen_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.z)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space x of a model-space coordinate (Processing `modelX`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn model_x(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_model_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.x)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space y of a model-space coordinate (Processing `modelY`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn model_y(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_model_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space z of a model-space coordinate (Processing `modelZ`).
    #[pyo3(signature = (x, y, z=0.0))]
    pub fn model_z(&self, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics_model_point(self.entity, Vec3::new(x, y, z))
            .map(|p| p.z)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space x of a screen coordinate at the given depth (Processing `worldX`).
    #[pyo3(signature = (sx, sy, depth=0.0))]
    pub fn world_x(&self, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics_world_from_screen(self.entity, sx, sy, depth)
            .map(|p| p.x)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space y of a screen coordinate at the given depth (Processing `worldY`).
    #[pyo3(signature = (sx, sy, depth=0.0))]
    pub fn world_y(&self, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics_world_from_screen(self.entity, sx, sy, depth)
            .map(|p| p.y)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// World-space z of a screen coordinate at the given depth (Processing `worldZ`).
    #[pyo3(signature = (sx, sy, depth=0.0))]
    pub fn world_z(&self, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics_world_from_screen(self.entity, sx, sy, depth)
            .map(|p| p.z)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// A box with one size for every side, or a width, height and depth.
    #[pyo3(name = "box", signature = (*args))]
    pub fn draw_box(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let (width, height, depth) = match args.len() {
            1 => {
                let size: f32 = args.get_item(0)?.extract()?;
                (size, size, size)
            }
            3 => (
                args.get_item(0)?.extract()?,
                args.get_item(1)?.extract()?,
                args.get_item(2)?.extract()?,
            ),
            n => {
                return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                    "box() takes 1 or 3 arguments ({n} given)"
                )));
            }
        };
        graphics_record_command(
            self.entity,
            DrawCommand::Box {
                width,
                height,
                depth,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "sphere", signature = (radius, sectors=32, stacks=18))]
    pub fn draw_sphere(&self, radius: f32, sectors: u32, stacks: u32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Sphere {
                radius,
                sectors,
                stacks,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "cylinder", signature = (radius, height, detail=24))]
    pub fn draw_cylinder(&self, radius: f32, height: f32, detail: u32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Cylinder {
                radius,
                height,
                detail,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "cone", signature = (radius, height, detail=24))]
    pub fn draw_cone(&self, radius: f32, height: f32, detail: u32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Cone {
                radius,
                height,
                detail,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "torus", signature = (radius, tube_radius, major_segments=24, minor_segments=16))]
    pub fn draw_torus(
        &self,
        radius: f32,
        tube_radius: f32,
        major_segments: u32,
        minor_segments: u32,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Torus {
                radius,
                tube_radius,
                major_segments,
                minor_segments,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "plane")]
    pub fn draw_plane(&self, width: f32, height: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Plane { width, height })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "capsule", signature = (radius, length, detail=24))]
    pub fn draw_capsule(&self, radius: f32, length: f32, detail: u32) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::Capsule {
                radius,
                length,
                detail,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "conical_frustum", signature = (radius_top, radius_bottom, height, detail=24))]
    pub fn draw_conical_frustum(
        &self,
        radius_top: f32,
        radius_bottom: f32,
        height: f32,
        detail: u32,
    ) -> PyResult<()> {
        graphics_record_command(
            self.entity,
            DrawCommand::ConicalFrustum {
                radius_top,
                radius_bottom,
                height,
                detail,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(name = "tetrahedron")]
    pub fn draw_tetrahedron(&self, radius: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Tetrahedron { radius })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn roughness(&self, value: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Roughness(value))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn metallic(&self, value: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Metallic(value))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn emissive(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let color = extract_color_with_mode(
            args,
            &graphics_get_color_mode(self.entity)
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        )?;
        graphics_record_command(self.entity, DrawCommand::Emissive(color))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn texture(&self, source: ImageRef) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Texture(source.texture()?))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_texture(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::NoTexture)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn texture_transform(&self, transform: crate::math::PyAffine2) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::TextureTransform(transform.0))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn unlit(&self) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Unlit)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Draws that follow are not lit.
    pub fn no_lights(&self) -> PyResult<()> {
        self.unlit()
    }

    /// Stores the drawing that follows in a geometry, a new one unless one is given.
    #[pyo3(signature = (geometry=None))]
    pub fn begin_geometry(&self, py: Python<'_>, geometry: Option<Py<Geometry>>) -> PyResult<()> {
        let entity = geometry.as_ref().map(|geometry| geometry.borrow(py).entity);
        graphics_begin_geometry(self.entity, entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        *self.recording_into.lock().unwrap() = geometry;
        Ok(())
    }

    /// Ends the recording and returns the geometry that holds it.
    pub fn end_geometry(&self, py: Python<'_>) -> PyResult<Py<Geometry>> {
        let entity = graphics_end_geometry(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        match self.recording_into.lock().unwrap().take() {
            Some(geometry) => Ok(geometry),
            None => Py::new(py, Geometry { entity }),
        }
    }

    /// Draws a geometry, at a position if one is given, stretched to a width and height if given.
    #[pyo3(signature = (geometry, x=None, y=None, w=None, h=None))]
    pub fn draw_geometry(
        &self,
        geometry: &Geometry,
        x: Option<f32>,
        y: Option<f32>,
        w: Option<f32>,
        h: Option<f32>,
    ) -> PyResult<()> {
        let size = match (w, h) {
            (Some(w), Some(h)) => Some(bevy::math::Vec2::new(w, h)),
            (None, None) => None,
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "give both a width and a height",
                ));
            }
        };
        if x.is_none() && y.is_none() && size.is_none() {
            return graphics_record_command(self.entity, DrawCommand::Geometry(geometry.entity))
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")));
        }
        let position = bevy::math::Vec2::new(x.unwrap_or(0.0), y.unwrap_or(0.0));
        graphics_draw_geometry_at(self.entity, geometry.entity, position, size)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (particles, geometry = None, topology = None))]
    pub fn particles(
        &self,
        particles: &crate::particles::Particles,
        geometry: Option<&Geometry>,
        topology: Option<&str>,
    ) -> PyResult<()> {
        let topology = match topology {
            Some(s) => geometry::Topology::parse(s).ok_or_else(|| {
                PyValueError::new_err(format!("particles(): unknown topology {s:?}"))
            })?,
            None => geometry::Topology::PointList,
        };
        graphics_record_command(
            self.entity,
            DrawCommand::Particles {
                particles: particles.entity,
                geometry: geometry.map(|g| g.entity),
                topology,
            },
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Adds a light to this frame.
    pub fn light(&self, light: &Light) -> PyResult<()> {
        graphics_light(self.entity, light.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn material(&self, material: &crate::material::Material) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::Material(material.entity))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn scale(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = if args.len() == 3 {
            extract_vec3(args)?
        } else if args.len() == 1 {
            match args.get_item(0)?.extract::<f32>() {
                Ok(s) => Vec3::splat(s),
                Err(_) => extract_vec2(args)?.extend(1.0),
            }
        } else {
            extract_vec2(args)?.extend(1.0)
        };
        graphics_record_command(self.entity, DrawCommand::Scale(v))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn shear_x(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::ShearX { angle })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn shear_y(&self, angle: f32) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::ShearY { angle })
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn blend_mode(&self, mode: &PyBlendMode) -> PyResult<()> {
        graphics_record_command(self.entity, DrawCommand::BlendMode(mode.blend))
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (intensity=processing_render::graphics::DEFAULT_BLOOM_INTENSITY, threshold=0.0))]
    pub fn bloom(&self, intensity: f32, threshold: f32) -> PyResult<()> {
        graphics_bloom(self.entity, intensity, threshold)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_bloom(&self) -> PyResult<()> {
        graphics_no_bloom(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (mode=processing::prelude::constants::PBR_NEUTRAL))]
    pub fn tonemapping(&self, mode: &str) -> PyResult<()> {
        let tonemapping = processing_render::graphics::parse_tonemapping(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown tonemapping {mode:?}")))?;
        graphics_tonemapping(self.entity, tonemapping)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn no_tonemapping(&self) -> PyResult<()> {
        graphics_no_tonemapping(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Composites a source onto this graphics with a blend mode (Processing
    /// `blend`). `src` is any sampleable input — an `Image`, webcam, or another
    /// `Graphics` (which is flushed first). Optional `src_rect`/`dst_rect` are
    /// `(x, y, w, h)` pixel regions (default full extent); the source is scaled
    /// into the dst region.
    #[pyo3(signature = (src, mode, *, src_rect=None, dst_rect=None, opacity=1.0))]
    pub fn blend(
        &self,
        src: &Bound<'_, PyAny>,
        mode: &PyBlendMode,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
        opacity: f32,
    ) -> PyResult<()> {
        blend_into(
            FilterTarget::Graphics(self.entity),
            (self.width as f32, self.height as f32),
            src,
            mode,
            src_rect,
            dst_rect,
            opacity,
        )
    }

    /// Copies pixels onto this graphics from an `Image`, webcam, `Graphics` or itself.
    #[pyo3(signature = (*args, src_rect=None, dst_rect=None))]
    pub fn copy(
        &self,
        args: &Bound<'_, PyTuple>,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
    ) -> PyResult<()> {
        let (src, rects) = match args.len() {
            0 => (None, None),
            1 => (Some(args.get_item(0)?), None),
            8 => (None, Some(args.extract::<[f32; 8]>()?)),
            9 => (
                Some(args.get_item(0)?),
                Some(args.get_slice(1, 9).extract::<[f32; 8]>()?),
            ),
            _ => {
                return Err(pyo3::exceptions::PyTypeError::new_err(
                    "copy() takes src, or sx, sy, sw, sh, dx, dy, dw, dh, or src followed by those eight",
                ));
            }
        };
        copy_into(
            FilterTarget::Graphics(self.entity),
            (self.width as f32, self.height as f32),
            src,
            rects,
            src_rect,
            dst_rect,
        )
    }

    /// Feedback pass: re-samples this graphics' previous frame with a
    /// zoom/rotate/offset transform and a per-frame `decay`, writing it back.
    /// On a context you don't clear each frame, call this at the start of
    /// `draw()` and then draw new content on top to get feedback trails.
    #[pyo3(signature = (*, decay=0.95, zoom=1.0, angle=0.0, offset=(0.0, 0.0)))]
    pub fn feedback(&self, decay: f32, zoom: f32, angle: f32, offset: (f32, f32)) -> PyResult<()> {
        use shader_value::ShaderValue;
        let filter = filter_feedback().map_err(rt_err)?;
        filter_set(filter, "decay", ShaderValue::Float(decay)).map_err(rt_err)?;
        filter_set(filter, "zoom", ShaderValue::Float(zoom)).map_err(rt_err)?;
        filter_set(filter, "angle", ShaderValue::Float(angle)).map_err(rt_err)?;
        filter_set(filter, "offset", ShaderValue::Float2([offset.0, offset.1])).map_err(rt_err)?;
        graphics_apply_filter(self.entity, filter).map_err(rt_err)
    }

    /// Applies a mask source's brightness as this graphics' alpha channel
    /// (Processing `mask`). `mask` may be an `Image`, webcam, or `Graphics`.
    pub fn mask(&self, mask: &Bound<'_, PyAny>) -> PyResult<()> {
        mask_into(FilterTarget::Graphics(self.entity), mask)
    }

    #[pyo3(name = "color_mode", signature = (mode, max1=None, max2=None, max3=None, max_alpha=None))]
    pub fn set_color_mode<'py>(
        &self,
        mode: &str,
        max1: Option<&Bound<'py, PyAny>>,
        max2: Option<&Bound<'py, PyAny>>,
        max3: Option<&Bound<'py, PyAny>>,
        max_alpha: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<()> {
        let space = crate::color::ColorSpace::parse(mode)
            .ok_or_else(|| PyValueError::new_err(format!("unknown color space: {mode:?}")))?;
        let parse = |obj: &Bound<'py, PyAny>| parse_numeric(obj);
        let new_mode = match (max1, max2, max3, max_alpha) {
            (None, _, _, _) => ColorMode::with_defaults(space),
            (Some(m), None, _, _) => ColorMode::with_uniform_max(space, parse(m)?),
            // the alpha range stays as it was
            (Some(m1), Some(m2), Some(m3), None) => ColorMode {
                space,
                max: [
                    Some(parse(m1)?),
                    Some(parse(m2)?),
                    Some(parse(m3)?),
                    self.current_color_mode()?.max[3],
                ],
            },
            (Some(m1), Some(m2), Some(m3), Some(ma)) => {
                ColorMode::new(space, parse(m1)?, parse(m2)?, parse(m3)?, parse(ma)?)
            }
            _ => return Err(PyRuntimeError::new_err("expected 1, 2, 4, or 5 arguments")),
        };
        graphics_set_color_mode(self.entity, new_mode)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn flush(&self) -> PyResult<()> {
        graphics_flush(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn begin_draw(&self) -> PyResult<()> {
        graphics_begin_draw(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn present(&self) -> PyResult<()> {
        graphics_present(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn end_draw(&self) -> PyResult<()> {
        graphics_end_draw(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        #[cfg(feature = "video")]
        processing_video::record_capture(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(())
    }

    /// Records this graphics to a video file, one frame each time it finishes drawing.
    #[cfg(feature = "video")]
    #[pyo3(signature = (path, *, fps=None, codec=crate::video::H264, hardware=None, crf=None, bitrate=None, realtime=false))]
    #[allow(clippy::too_many_arguments)]
    pub fn begin_record(
        &self,
        path: &str,
        fps: Option<f64>,
        codec: u8,
        hardware: Option<bool>,
        crf: Option<u8>,
        bitrate: Option<u64>,
        realtime: bool,
    ) -> PyResult<()> {
        let settings = crate::video::record_settings(fps, codec, hardware, crf, bitrate, realtime)?;
        processing_video::record_begin(self.entity, path, settings)
            .map(|_| ())
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Finishes the recording and returns the number of frames in the file.
    #[cfg(feature = "video")]
    pub fn end_record(&self) -> PyResult<u64> {
        processing_video::record_end(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn mode_3d(&self) -> PyResult<()> {
        graphics_mode_3d(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn mode_2d(&self) -> PyResult<()> {
        graphics_mode_2d(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn camera_position(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        transform_set_position(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn camera_look_at(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        transform_look_at(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// `camera()` restores the default `mode_3d()` view. `camera(eye, center, up)`
    /// takes three vectors, or nine numbers as in Processing.
    #[pyo3(signature = (*args))]
    pub fn camera(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let (eye, center, up) = match args.len() {
            0 => (
                Vec3::new(0.0, 0.0, self.view_defaults()?.camera_z),
                Vec3::ZERO,
                Vec3::Y,
            ),
            3 | 9 => {
                let n = args.len() / 3;
                let part = |i: usize| extract_vec3(&args.get_slice(i * n, (i + 1) * n));
                (part(0)?, part(1)?, part(2)?)
            }
            n => {
                return Err(pyo3::exceptions::PyTypeError::new_err(format!(
                    "camera() takes 0, 3 or 9 arguments ({n} given)"
                )));
            }
        };
        graphics_camera(self.entity, eye, center, up)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Arguments left out take the `mode_3d()` defaults: 60 degree `fov`, the
    /// canvas aspect, `near` 1 and `far` ten times the camera distance.
    #[pyo3(signature = (fov=None, aspect=None, near=None, far=None))]
    pub fn perspective(
        &self,
        fov: Option<f32>,
        aspect: Option<f32>,
        near: Option<f32>,
        far: Option<f32>,
    ) -> PyResult<()> {
        let defaults = self.view_defaults()?;
        let near = near.unwrap_or(defaults.near);
        graphics_perspective(
            self.entity,
            fov.unwrap_or(defaults.fov),
            aspect,
            near,
            far.unwrap_or(defaults.far),
            Vec4::new(0.0, 0.0, -1.0, -near),
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Defaults to the canvas bounds, `near` 0 and `far` ten times the camera
    /// distance, as Processing's `ortho()`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (left=None, right=None, bottom=None, top=None, near=None, far=None))]
    pub fn ortho(
        &self,
        left: Option<f32>,
        right: Option<f32>,
        bottom: Option<f32>,
        top: Option<f32>,
        near: Option<f32>,
        far: Option<f32>,
    ) -> PyResult<()> {
        let defaults = self.view_defaults()?;
        let (half_w, half_h) = (defaults.width / 2.0, defaults.height / 2.0);
        graphics_ortho(
            self.entity,
            left.unwrap_or(-half_w),
            right.unwrap_or(half_w),
            bottom.unwrap_or(-half_h),
            top.unwrap_or(half_h),
            near.unwrap_or(0.0),
            far.unwrap_or(defaults.far),
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// A perspective view through a window at distance `near`, which need not be centered;
    /// `bottom` and `top` are heights above the view axis, as in Processing.
    #[allow(clippy::too_many_arguments)]
    pub fn frustum(
        &self,
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        near: f32,
        far: f32,
    ) -> PyResult<()> {
        graphics_frustum(self.entity, left, right, bottom, top, near, far)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn orbit_camera(&self) -> PyResult<()> {
        graphics_orbit_camera(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn free_camera(&self) -> PyResult<()> {
        graphics_free_camera(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn pan_camera(&self) -> PyResult<()> {
        graphics_pan_camera(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn disable_camera(&self) -> PyResult<()> {
        graphics_disable_camera_controller(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn camera_distance(&self, distance: f32) -> PyResult<()> {
        camera_set_distance(self.entity, distance)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyo3(signature = (*args))]
    pub fn camera_center(&self, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        let v = extract_vec3(args)?;
        camera_set_center(self.entity, v).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn camera_min_distance(&self, min: f32) -> PyResult<()> {
        camera_set_min_distance(self.entity, min)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn camera_max_distance(&self, max: f32) -> PyResult<()> {
        camera_set_max_distance(self.entity, max)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn camera_speed(&self, speed: f32) -> PyResult<()> {
        camera_set_speed(self.entity, speed).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    pub fn camera_reset(&self) -> PyResult<()> {
        camera_reset(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Adds a directional light to this frame; a strength of 1 lights a white surface facing it to white.
    #[pyo3(signature = (color, strength=1.0, *, position=None, look_at=None))]
    pub fn directional_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
    ) -> PyResult<()> {
        let kind = LightKind::directional(self.light_color(color)?, strength);
        self.add_light(kind, position, look_at)
    }

    /// Adds a point light to this frame; with a `reach` it dims with distance and has its strength at that distance.
    #[pyo3(signature = (color, strength=1.0, *, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    pub fn point_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<()> {
        let falloff = light::Falloff {
            reach,
            exponent: falloff,
            range,
        };
        let kind = LightKind::point(self.light_color(color)?, strength, falloff, radius);
        self.add_light(kind, position, look_at)
    }

    /// Adds a spot light to this frame; `angle` is from its axis to the edge of the cone.
    #[pyo3(signature = (color, strength=1.0, *, angle=std::f32::consts::FRAC_PI_4, softness=0.15, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    pub fn spot_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        angle: f32,
        softness: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<()> {
        let falloff = light::Falloff {
            reach,
            exponent: falloff,
            range,
        };
        let kind = LightKind::spot(
            self.light_color(color)?,
            strength,
            falloff,
            radius,
            angle,
            softness,
        );
        self.add_light(kind, position, look_at)
    }

    /// Adds light from every direction to this frame; a strength of 1 shows surfaces in their own color.
    #[pyo3(signature = (color, strength=1.0))]
    pub fn ambient_light(&self, color: &Bound<'_, PyAny>, strength: f32) -> PyResult<()> {
        graphics_ambient_light(self.entity, self.light_color(color)?, strength)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Adds the default lighting to this frame: a gray ambient light and a light along the -z axis.
    pub fn lights(&self) -> PyResult<()> {
        graphics_lights(self.entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Creates a directional light.
    #[pyo3(signature = (color, strength=1.0, *, position=None, look_at=None))]
    pub fn create_directional_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
    ) -> PyResult<Light> {
        let color = self.light_color(color)?;
        let entity = light_create_directional(self.entity, color, strength)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Light::placed(entity, position, look_at)
    }

    /// Creates a point light.
    #[pyo3(signature = (color, strength=1.0, *, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    pub fn create_point_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<Light> {
        let color = self.light_color(color)?;
        let falloff = light::Falloff {
            reach,
            exponent: falloff,
            range,
        };
        let entity = light_create_point(self.entity, color, strength, falloff, radius)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Light::placed(entity, position, look_at)
    }

    /// Creates a spot light.
    #[pyo3(signature = (color, strength=1.0, *, angle=std::f32::consts::FRAC_PI_4, softness=0.15, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    pub fn create_spot_light(
        &self,
        color: &Bound<'_, PyAny>,
        strength: f32,
        angle: f32,
        softness: f32,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<Light> {
        let color = self.light_color(color)?;
        let falloff = light::Falloff {
            reach,
            exponent: falloff,
            range,
        };
        let entity = light_create_spot(
            self.entity,
            color,
            strength,
            falloff,
            radius,
            angle,
            softness,
        )
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Light::placed(entity, position, look_at)
    }

    #[getter]
    fn mouse_x(&self) -> PyResult<f32> {
        input::mouse_x(self.surface.entity, self.width)
    }

    #[getter]
    fn mouse_y(&self) -> PyResult<f32> {
        input::mouse_y(self.surface.entity, self.height)
    }

    #[getter]
    fn pmouse_x(&self) -> PyResult<f32> {
        input::pmouse_x(self.surface.entity, self.width)
    }

    #[getter]
    fn pmouse_y(&self) -> PyResult<f32> {
        input::pmouse_y(self.surface.entity, self.height)
    }

    #[getter]
    fn mouse_is_pressed(&self) -> PyResult<bool> {
        input::mouse_is_pressed()
    }

    /// Whether the mouse is over the window.
    #[getter]
    fn mouse_inside(&self) -> PyResult<bool> {
        input::mouse_inside(self.surface.entity)
    }

    #[getter]
    fn mouse_button(&self) -> PyResult<Option<String>> {
        input::mouse_button()
    }

    #[getter]
    fn moved_x(&self) -> PyResult<f32> {
        input::moved_x()
    }

    #[getter]
    fn moved_y(&self) -> PyResult<f32> {
        input::moved_y()
    }

    #[getter]
    fn key(&self) -> PyResult<Option<String>> {
        input::key()
    }

    #[getter]
    fn key_code(&self) -> PyResult<Option<u32>> {
        input::key_code()
    }

    #[getter]
    fn key_is_pressed(&self) -> PyResult<bool> {
        input::key_is_pressed()
    }
}

impl Graphics {
    /// A light's color, written like the arguments of `fill()`; several channels go in a tuple.
    fn light_color(&self, color: &Bound<'_, PyAny>) -> PyResult<bevy::color::Color> {
        crate::color::extract_color(color, &self.current_color_mode()?)
    }

    fn add_light(
        &self,
        kind: LightKind,
        position: Option<Vec3Like>,
        look_at: Option<Vec3Like>,
    ) -> PyResult<()> {
        let mut transform = Transform::default();
        if let Some(position) = position {
            transform.translation = position.into_vec3();
        }
        if let Some(target) = look_at {
            transform.look_at(target.into_vec3(), Vec3::Y);
        }
        graphics_immediate_light(self.entity, kind, transform)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }
}

#[cfg(feature = "cuda")]
#[pymethods]
impl Graphics {
    pub fn cuda(&self) -> PyResult<CudaImage> {
        processing_cuda::cuda_export(self.entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(CudaImage::new(self.entity))
    }

    pub fn update_from(&self, obj: &Bound<'_, pyo3::PyAny>) -> PyResult<()> {
        cuda_import_from_interface(self.entity, obj)
    }
}

/// The sketch's own graphics, which the global drawing functions draw to.
pub(crate) fn main_graphics(py: Python<'_>) -> PyResult<Entity> {
    let module = PyModule::import(py, "processing_py.processing_py")?;
    get_graphics(&module)?
        .map(|graphics| graphics.entity)
        .ok_or_else(|| PyRuntimeError::new_err("call size() first"))
}

pub fn get_graphics<'py>(module: &Bound<'py, PyModule>) -> PyResult<Option<PyRef<'py, Graphics>>> {
    let Ok(attr) = module.getattr("_graphics") else {
        return Ok(None);
    };
    if attr.is_none() {
        return Ok(None);
    }
    let g = attr
        .cast_into::<Graphics>()
        .map_err(|_| PyRuntimeError::new_err("invalid graphics context"))?
        .try_borrow()
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    Ok(Some(g))
}

pub fn get_graphics_mut<'py>(
    module: &Bound<'py, PyModule>,
) -> PyResult<Option<PyRefMut<'py, Graphics>>> {
    let Ok(attr) = module.getattr("_graphics") else {
        return Ok(None);
    };
    if attr.is_none() {
        return Ok(None);
    }
    let g = attr
        .cast_into::<Graphics>()
        .map_err(|_| PyRuntimeError::new_err("invalid graphics context"))?
        .try_borrow_mut()
        .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    Ok(Some(g))
}
