use bevy::prelude::Entity;
use processing::prelude::*;
use pyo3::{
    exceptions::{PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyTuple},
};
use shader_value::ShaderValue;

use crate::material::py_to_shader_value;
use crate::shader::Shader;

pub const INVERT_U8: u8 = 0;
pub const GRAY_U8: u8 = 1;
pub const THRESHOLD_U8: u8 = 2;
pub const POSTERIZE_U8: u8 = 3;
pub const BLUR_U8: u8 = 4;
pub const OPAQUE_U8: u8 = 5;
pub const ERODE_U8: u8 = 6;
pub const DILATE_U8: u8 = 7;

fn resolve_user_filter(
    shader_entity: Entity,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Entity> {
    if !args.is_empty() {
        return Err(PyValueError::new_err(
            "filter(shader): parameters must be passed as keyword arguments",
        ));
    }
    let entity =
        filter_create(shader_entity).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
    if let Some(kwargs) = kwargs {
        for (key, value) in kwargs.iter() {
            let name: String = key.extract()?;
            if name == "passes" {
                let passes: u32 = value.extract()?;
                filter_set_passes(entity, passes)
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                continue;
            }
            let sv = py_to_shader_value(&value)?;
            filter_set(entity, &name, sv).map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        }
    }
    Ok(entity)
}

fn create_builtin(kind: u8) -> PyResult<Entity> {
    let result = match kind {
        INVERT_U8 => filter_invert(),
        GRAY_U8 => filter_gray(),
        THRESHOLD_U8 => filter_threshold(),
        POSTERIZE_U8 => filter_posterize(),
        BLUR_U8 => filter_blur(),
        OPAQUE_U8 => filter_opaque(),
        ERODE_U8 => filter_erode(),
        DILATE_U8 => filter_dilate(),
        n => {
            return Err(PyValueError::new_err(format!(
                "filter(): unknown or unimplemented filter constant {n}"
            )));
        }
    };
    result.map_err(|e| PyRuntimeError::new_err(format!("{e}")))
}

pub fn resolve_filter(
    kind: &Bound<'_, PyAny>,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Entity> {
    if let Ok(shader) = kind.extract::<PyRef<Shader>>() {
        return resolve_user_filter(shader.entity, args, kwargs);
    }

    // `OPAQUE` is one constant, shared with `blend_mode()`
    let opaque = kind
        .extract::<PyRef<crate::graphics::PyBlendMode>>()
        .is_ok_and(|mode| mode.is_opaque());
    let kind_u8 = if opaque {
        Ok(OPAQUE_U8)
    } else {
        kind.extract::<u8>()
    };
    let Ok(kind_u8) = kind_u8 else {
        return Err(PyTypeError::new_err(
            "filter(): first argument must be a filter constant (INVERT, GRAY, ...) or a Shader",
        ));
    };
    let entity = create_builtin(kind_u8)?;
    let set = |name: &str, value: ShaderValue| {
        filter_set(entity, name, value).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    };

    match kind_u8 {
        INVERT_U8 => reject_params(args, kwargs, "INVERT")?,
        GRAY_U8 => reject_params(args, kwargs, "GRAY")?,
        OPAQUE_U8 => reject_params(args, kwargs, "OPAQUE")?,
        ERODE_U8 => reject_params(args, kwargs, "ERODE")?,
        DILATE_U8 => reject_params(args, kwargs, "DILATE")?,
        THRESHOLD_U8 => {
            let params = ThresholdParams::parse(args, kwargs)?;
            set("level", ShaderValue::Float(params.level))?;
            set("soften", ShaderValue::Float(params.soften))?;
            set("channel", ShaderValue::UInt(params.channel))?;
            set("compare", ShaderValue::UInt(params.compare))?;
            set("alpha", ShaderValue::UInt(params.alpha))?;
        }
        POSTERIZE_U8 => {
            let levels_f = parse_scalar(args, kwargs, "POSTERIZE", "levels", None)?;
            if !(2.0..=255.0).contains(&levels_f) || levels_f.fract() != 0.0 {
                return Err(PyValueError::new_err(
                    "filter(POSTERIZE, levels): levels must be an integer in 2..=255",
                ));
            }
            set("levels", ShaderValue::UInt(levels_f as u32))?;
        }
        BLUR_U8 => {
            let radius = parse_scalar(args, kwargs, "BLUR", "radius", Some(1.0))?;
            set("radius", ShaderValue::Float(radius))?;
        }
        _ => {}
    }

    Ok(entity)
}

fn reject_params(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    name: &str,
) -> PyResult<()> {
    if args.len() > 0 {
        return Err(PyValueError::new_err(format!(
            "filter({name}): takes no parameters, got {} positional",
            args.len()
        )));
    }
    if let Some(kw) = kwargs
        && !kw.is_empty()
    {
        return Err(PyValueError::new_err(format!(
            "filter({name}): takes no parameters"
        )));
    }
    Ok(())
}

/// `filter(THRESHOLD, level=0.5, *, channel=MAX, compare=GEQ, soften=0, alpha=KEEP)`.
struct ThresholdParams {
    level: f32,
    soften: f32,
    channel: u32,
    compare: u32,
    alpha: u32,
}

impl ThresholdParams {
    fn parse(args: &Bound<'_, PyTuple>, kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        use processing::prelude::constants as c;
        use processing_render::render::filter::threshold as t;

        if args.len() > 1 {
            return Err(PyValueError::new_err(format!(
                "filter(THRESHOLD): expected at most 1 positional arg, got {}",
                args.len()
            )));
        }
        let mut params = ThresholdParams {
            level: 0.5,
            soften: 0.0,
            channel: t::CHANNEL_MAX,
            compare: t::COMPARE_GEQ,
            alpha: t::ALPHA_KEEP,
        };
        let mut level = match args.len() {
            0 => None,
            _ => Some(args.get_item(0)?.extract::<f32>()?),
        };
        for (key, value) in kwargs.into_iter().flat_map(|kw| kw.iter()) {
            let name: String = key.extract()?;
            match name.as_str() {
                "level" => {
                    if level.is_some() {
                        return Err(PyValueError::new_err(
                            "filter(THRESHOLD): got both positional and keyword `level`",
                        ));
                    }
                    level = Some(value.extract::<f32>()?);
                }
                "soften" => {
                    params.soften = value.extract::<f32>()?;
                    if params.soften < 0.0 {
                        return Err(PyValueError::new_err(
                            "filter(THRESHOLD): soften must be 0 or more",
                        ));
                    }
                }
                "channel" => {
                    params.channel = one_of(
                        &value,
                        "channel",
                        &[
                            (c::MAX, t::CHANNEL_MAX),
                            (c::LUMINANCE, t::CHANNEL_LUMINANCE),
                            (c::RED, t::CHANNEL_RED),
                            (c::GREEN, t::CHANNEL_GREEN),
                            (c::BLUE, t::CHANNEL_BLUE),
                            (c::ALPHA, t::CHANNEL_ALPHA),
                            (c::MEAN, t::CHANNEL_MEAN),
                        ],
                    )?;
                }
                "compare" => {
                    params.compare = one_of(
                        &value,
                        "compare",
                        &[
                            (c::GEQ, t::COMPARE_GEQ),
                            (c::GREATER, t::COMPARE_GREATER),
                            (c::LEQ, t::COMPARE_LEQ),
                            (c::LESS, t::COMPARE_LESS),
                            (c::EQ, t::COMPARE_EQ),
                            (c::NEQ, t::COMPARE_NEQ),
                        ],
                    )?;
                }
                "alpha" => {
                    params.alpha = one_of(
                        &value,
                        "alpha",
                        &[
                            (c::KEEP, t::ALPHA_KEEP),
                            (c::SAME, t::ALPHA_SAME),
                            (c::ONE, t::ALPHA_ONE),
                        ],
                    )?;
                }
                other => {
                    return Err(PyValueError::new_err(format!(
                        "filter(THRESHOLD): unknown keyword arg `{other}` (expected `level`, \
                         `channel`, `compare`, `soften` or `alpha`)"
                    )));
                }
            }
        }
        if let Some(level) = level {
            params.level = level;
        }
        Ok(params)
    }
}

/// The code of the constant `value` names, out of `choices`.
fn one_of(value: &Bound<'_, PyAny>, param: &str, choices: &[(&str, u32)]) -> PyResult<u32> {
    let expected = || {
        let names: Vec<String> = choices.iter().map(|(n, _)| n.to_uppercase()).collect();
        names.join(", ")
    };
    let Ok(name) = value.extract::<String>() else {
        return Err(PyTypeError::new_err(format!(
            "filter(THRESHOLD): {param} must be one of {}",
            expected()
        )));
    };
    choices
        .iter()
        .find(|(n, _)| name.eq_ignore_ascii_case(n))
        .map(|(_, code)| *code)
        .ok_or_else(|| {
            PyValueError::new_err(format!(
                "filter(THRESHOLD): unknown {param} {name:?} (expected one of {})",
                expected()
            ))
        })
}

fn parse_scalar(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    filter_name: &str,
    kw_name: &str,
    default: Option<f32>,
) -> PyResult<f32> {
    if args.len() > 1 {
        return Err(PyValueError::new_err(format!(
            "filter({filter_name}): expected at most 1 positional arg, got {}",
            args.len()
        )));
    }
    if let Some(kw) = kwargs {
        for key in kw.keys().iter() {
            let k_str = key.str().map(|s| s.to_string()).unwrap_or_default();
            if k_str != kw_name {
                return Err(PyValueError::new_err(format!(
                    "filter({filter_name}): unknown keyword arg `{k_str}` (expected `{kw_name}`)"
                )));
            }
        }
    }

    let from_kw = kwargs
        .and_then(|kw| kw.get_item(kw_name).ok().flatten())
        .map(|v| v.extract::<f32>())
        .transpose()?;

    let from_pos = if args.len() > 0 {
        Some(args.get_item(0)?.extract::<f32>()?)
    } else {
        None
    };

    match (from_pos, from_kw) {
        (Some(_), Some(_)) => Err(PyValueError::new_err(format!(
            "filter({filter_name}): got both positional and keyword `{kw_name}`"
        ))),
        (Some(v), None) | (None, Some(v)) => Ok(v),
        (None, None) => default.ok_or_else(|| {
            PyValueError::new_err(format!(
                "filter({filter_name}): missing required parameter `{kw_name}`"
            ))
        }),
    }
}
