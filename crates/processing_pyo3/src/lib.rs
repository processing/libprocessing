//! # processing_pyo3
//!
//! A Python module that exposes libprocessing using pyo3.

//! In processing4 Java, the sketch runs implicitly inside a class that extends PApplet and
//! executes main. This means that all PAplet methods can be called directly without an explicit
//! receiver.
//!
//! To allow Python users to create a similar experience, we provide module-level
//! functions that forward to a singleton Graphics object pub(crate) behind the scenes.
pub(crate) mod color;
pub(crate) mod compute;
#[cfg(feature = "cuda")]
pub(crate) mod cuda;
mod dmx;
pub(crate) mod filter;
mod glfw;
mod gltf;
mod graphics;
mod host;
mod input;
pub(crate) mod material;
pub(crate) mod math;
mod midi;
mod model;
mod monitor;
mod osc;
pub(crate) mod particles;
mod renderer;
mod serial;
pub(crate) mod shader;
mod surface;
mod svg;
mod time;
#[cfg(feature = "video")]
mod video;
#[cfg(feature = "webcam")]
mod webcam;

use compute::{Buffer, Compute};
use graphics::{
    Font, Geometry, Graphics, Image, Light, PyBlendMode, Sampler, get_graphics, get_graphics_mut,
};
use material::Material;

use pyo3::{
    BoundObject,
    exceptions::PyRuntimeError,
    prelude::*,
    types::{PyDict, PyList, PyTuple},
};
use shader::Shader;
use std::ffi::CString;

/// Register a window `Graphics` in the module's `_windows` list so the run loop
/// draws + presents it each frame.
fn register_window(module: &Bound<'_, PyModule>, window: &Py<Graphics>) -> PyResult<()> {
    let list = match module.getattr("_windows") {
        Ok(existing) if !existing.is_none() => existing
            .cast_into::<PyList>()
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?,
        _ => {
            let list = PyList::empty(module.py());
            module.setattr("_windows", &list)?;
            list
        }
    };
    list.append(window)?;
    Ok(())
}

/// Stop driving windows that have closed.
fn forget_closed_windows(module: &Bound<'_, PyModule>, main: &Graphics) -> PyResult<()> {
    let Ok(windows) = module.getattr("_windows") else {
        return Ok(());
    };
    let Ok(list) = windows.cast_into::<PyList>() else {
        return Ok(());
    };
    for index in (0..list.len()).rev() {
        let window = list
            .get_item(index)?
            .cast_into::<Graphics>()
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let surface = window.borrow().surface.entity;
        if !main.surface.has_window(surface) {
            list.del_item(index)?;
        }
    }
    Ok(())
}

/// All window `Graphics` the run loop should drive: the main canvas (`_graphics`)
/// followed by any `create_window` results (`_windows`).
fn collect_windows(module: &Bound<'_, PyModule>) -> PyResult<Vec<Py<Graphics>>> {
    let mut out = Vec::new();
    if let Ok(main) = module.getattr("_graphics")
        && !main.is_none()
    {
        out.push(
            main.cast_into::<Graphics>()
                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?
                .unbind(),
        );
    }
    if let Ok(windows) = module.getattr("_windows")
        && let Ok(list) = windows.cast_into::<PyList>()
    {
        for item in list.iter() {
            out.push(
                item.cast_into::<Graphics>()
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?
                    .unbind(),
            );
        }
    }
    Ok(out)
}

/// Replace the first run of `#` characters in `pattern` with a zero-padded frame
/// number (Processing `saveFrame` semantics, e.g. `frame-####.png`).
fn substitute_frame_number(pattern: &str, n: u32) -> String {
    match pattern.find('#') {
        Some(start) => {
            let hashes = pattern[start..].chars().take_while(|c| *c == '#').count();
            format!(
                "{}{:0width$}{}",
                &pattern[..start],
                n,
                &pattern[start + hashes..],
                width = hashes
            )
        }
        None => pattern.to_string(),
    }
}

use bevy::log::warn;
use gltf::Gltf;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::env;

#[derive(Clone, Copy)]
pub(crate) struct LoopState {
    looping: bool,
    redraw_requested: bool,
    exit_requested: bool,
    /// Set by `frame_rate(fps)`. `run()` sleeps out the rest of each frame.
    frame_interval: Option<std::time::Duration>,
}

impl Default for LoopState {
    fn default() -> Self {
        Self {
            looping: true,
            redraw_requested: false,
            exit_requested: false,
            frame_interval: None,
        }
    }
}

/// Input history the derived callbacks need across frames.
#[derive(Clone, Copy, Default)]
pub(crate) struct EventState {
    /// Pressed and not dragged since, so the release is a click.
    click_pending: bool,
    canvas_size: Option<(u32, u32)>,
}

thread_local! {
    pub(crate) static LAST_GLOBALS: RefCell<HashMap<&'static str, Py<PyAny>>> = RefCell::new(HashMap::new());
    pub(crate) static LOOP_STATE: Cell<LoopState> = Cell::new(LoopState::default());
    pub(crate) static EVENT_STATE: Cell<EventState> = Cell::new(EventState::default());
    pub(crate) static NOISE: RefCell<processing_core::noise::Noise> = RefCell::new(new_noise());
}

/// A sketch's noise field: randomly seeded, fixed under CI so captures are stable.
pub(crate) fn new_noise() -> processing_core::noise::Noise {
    processing_core::noise::Noise::new(if processing_render::ci::enabled() {
        0
    } else {
        rand::random()
    })
}

fn update_loop_state(f: impl FnOnce(&mut LoopState)) {
    LOOP_STATE.with(|s| {
        let mut state = s.get();
        f(&mut state);
        s.set(state);
    });
}

/// Writes a new value to globals, iff the new value does not match a previous tracked value.
pub(crate) fn set_tracked<'py, V>(
    globals: &Bound<'py, PyAny>,
    name: &'static str,
    new_value: V,
) -> PyResult<()>
where
    V: IntoPyObject<'py>,
    PyErr: From<V::Error>,
{
    let py = globals.py();
    let owned: Py<PyAny> = new_value.into_pyobject(py)?.into_any().unbind();

    let user_shadowed = LAST_GLOBALS.with(|cache| -> PyResult<bool> {
        let cache = cache.borrow();
        let Some(last) = cache.get(name) else {
            return Ok(false);
        };
        match globals.get_item(name) {
            Ok(current) => Ok(!current.eq(last.bind(py))?),
            // key isn't in globals, either because the dict is fresh (livecode reload etc)
            // or the user deleted it so we can safely repopulate
            Err(_) => Ok(false),
        }
    })?;

    if !user_shadowed {
        globals.set_item(name, owned.clone_ref(py))?;
        LAST_GLOBALS.with(|cache| {
            cache.borrow_mut().insert(name, owned);
        });
    }

    Ok(())
}

fn canvas_size(graphics: &Graphics) -> PyResult<(u32, u32)> {
    let err =
        |e: processing::prelude::error::ProcessingError| PyRuntimeError::new_err(format!("{e}"));
    let width = ::processing::prelude::surface_width(graphics.surface.entity).map_err(err)?;
    let height = ::processing::prelude::surface_height(graphics.surface.entity).map_err(err)?;
    Ok((
        if width == 0 { graphics.width } else { width },
        if height == 0 { graphics.height } else { height },
    ))
}

fn sync_globals(module: &Bound<'_, PyModule>, globals: &Bound<'_, PyAny>) -> PyResult<()> {
    let graphics =
        get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
    let (width, height) = canvas_size(&graphics)?;
    input::sync_globals(globals, graphics.surface.entity, width, height)?;
    surface::sync_globals(globals, &graphics.surface, width, height)?;
    time::sync_globals(globals)?;
    Ok(())
}

/// The main canvas's color mode, or the default before `size()`.
fn current_color_mode(module: &Bound<'_, PyModule>) -> PyResult<color::ColorMode> {
    match get_graphics(module)? {
        Some(graphics) => graphics.current_color_mode(),
        None => Ok(color::ColorMode::default()),
    }
}

fn mouse_event(module: &Bound<'_, PyModule>) -> PyResult<Py<PyAny>> {
    // the graphics borrow has to end before the callback runs, which may draw
    let event = {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        let (width, height) = canvas_size(&graphics)?;
        input::MouseEvent::current(graphics.surface.entity, width, height)?
    };
    Ok(Py::new(module.py(), event)?.into_any())
}

fn key_event(module: &Bound<'_, PyModule>) -> PyResult<Py<PyAny>> {
    Ok(Py::new(module.py(), input::KeyEvent::current()?)?.into_any())
}

fn typed_event(module: &Bound<'_, PyModule>) -> PyResult<Py<PyAny>> {
    Ok(Py::new(module.py(), input::KeyEvent::typed()?)?.into_any())
}

fn no_event(module: &Bound<'_, PyModule>) -> PyResult<Py<PyAny>> {
    Ok(module.py().None())
}

/// Calls the sketch's `name` callback, with an event if it takes a parameter
/// (`def mouse_pressed(e)`), as py5 and Processing's `mousePressed(MouseEvent)` do.
/// In a sketch with a model, the model comes first.
fn call_event_callback(
    module: &Bound<'_, PyModule>,
    locals: &Bound<'_, PyAny>,
    name: &str,
    event: fn(&Bound<'_, PyModule>) -> PyResult<Py<PyAny>>,
) -> PyResult<()> {
    let Ok(cb) = locals.get_item(name) else {
        return Ok(());
    };
    if !cb.is_callable() {
        return Ok(());
    }
    if model::event(module, &cb, || event(module))? {
        return Ok(());
    }
    let inspect = PyModule::import(module.py(), "inspect")?;
    // builtins without a signature can't take our event either
    let takes_event = inspect
        .call_method1("signature", (&cb,))
        .and_then(|sig| sig.getattr("parameters")?.len())
        .is_ok_and(|n| n > 0);
    if takes_event {
        cb.call1((event(module)?,))?;
    } else {
        cb.call0()?;
    }
    Ok(())
}

/// Prints an error raised while live-coding; exits and interrupts still propagate.
fn report_live_error(py: Python<'_>, e: PyErr) -> PyResult<()> {
    if !e.is_instance_of::<pyo3::exceptions::PyException>(py) {
        return Err(e);
    }
    e.print(py);
    Ok(())
}

fn dispatch_event_callbacks(
    module: &Bound<'_, PyModule>,
    locals: &Bound<'_, PyAny>,
) -> PyResult<()> {
    use processing::prelude::*;
    let err =
        |e: processing::prelude::error::ProcessingError| PyRuntimeError::new_err(format!("{e}"));

    serial::dispatch(module, locals)?;

    let update_events = |f: &dyn Fn(&mut EventState)| {
        EVENT_STATE.with(|s| {
            let mut state = s.get();
            f(&mut state);
            s.set(state);
        })
    };

    let size = {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        canvas_size(&graphics)?
    };
    let previous = EVENT_STATE.with(|s| s.get().canvas_size);
    update_events(&|s| s.canvas_size = Some(size));
    if previous.is_some_and(|p| p != size) {
        call_event_callback(module, locals, "window_resized", no_event)?;
    }

    let surface = get_graphics(module)?
        .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?
        .surface
        .entity;
    if input_mouse_entered(surface).map_err(err)? {
        call_event_callback(module, locals, "mouse_entered", mouse_event)?;
    }
    if input_mouse_exited(surface).map_err(err)? {
        call_event_callback(module, locals, "mouse_exited", mouse_event)?;
    }
    if input_mouse_any_just_pressed().map_err(err)? {
        update_events(&|s| s.click_pending = true);
        call_event_callback(module, locals, "mouse_pressed", mouse_event)?;
    }
    if input_mouse_moved().map_err(err)? {
        if input_mouse_is_pressed().map_err(err)? {
            update_events(&|s| s.click_pending = false);
            call_event_callback(module, locals, "mouse_dragged", mouse_event)?;
        } else {
            call_event_callback(module, locals, "mouse_moved", mouse_event)?;
        }
    }
    if input_mouse_any_just_released().map_err(err)? {
        call_event_callback(module, locals, "mouse_released", mouse_event)?;
        if EVENT_STATE.with(|s| s.get().click_pending) {
            update_events(&|s| s.click_pending = false);
            call_event_callback(module, locals, "mouse_clicked", mouse_event)?;
        }
    }
    if input_mouse_scrolled().map_err(err)? {
        call_event_callback(module, locals, "mouse_wheel", mouse_event)?;
    }
    if input_key_any_just_pressed().map_err(err)? {
        call_event_callback(module, locals, "key_pressed", key_event)?;
    }
    // Processing's keyTyped: only text, which an input method can deliver with no key press
    if input_key_typed()
        .map_err(err)?
        .is_some_and(|c| !c.is_control())
    {
        // `key` is the text typed while key_typed runs, whatever key was pressed after it
        set_tracked(locals, "key", input::typed()?)?;
        let called = call_event_callback(module, locals, "key_typed", typed_event);
        set_tracked(locals, "key", input::key()?)?;
        called?;
    }
    if input_key_any_just_released().map_err(err)? {
        call_event_callback(module, locals, "key_released", key_event)?;
    }
    Ok(())
}

fn create_graphics_context(
    module: &Bound<'_, PyModule>,
    width: u32,
    height: u32,
    transparent: bool,
) -> PyResult<()> {
    let py = module.py();
    let env = detect_environment(module)?;

    let interactive = env != "script";
    let log_level = if interactive {
        Some("error")
    } else {
        Some("warn")
    };

    let has_existing = module
        .getattr("_graphics")
        .ok()
        .map(|a| !a.is_none())
        .unwrap_or(false);
    if has_existing {
        module.setattr("_graphics", py.None())?;
    }

    match env.as_str() {
        "embedded" => {
            let asset_path = match embedded_asset_root(module)? {
                Some(root) => root,
                None => get_asset_root()?,
            };
            let hdr = embedded_hdr(module)?;
            let host_log_level = embedded_log_level(module)?;
            let log_level = host_log_level.as_deref().or(log_level);
            let graphics =
                Graphics::new_offscreen(width, height, asset_path.as_str(), log_level, hdr)?;
            module.setattr("_graphics", graphics)?;
        }
        "jupyter" => {
            let asset_path = get_asset_root()?;
            let graphics =
                Graphics::new_offscreen(width, height, asset_path.as_str(), log_level, false)?;
            module.setattr("_graphics", graphics)?;

            if !has_existing {
                let code = CString::new(JUPYTER_POST_EXECUTE_CODE)?;
                py.run(code.as_c_str(), None, None).map_err(|e| {
                    PyRuntimeError::new_err(format!("Failed to register Jupyter hooks: {e}"))
                })?;
            }
        }
        "ipython" => {
            let asset_path = get_asset_root()?;
            let graphics =
                Graphics::new(width, height, asset_path.as_str(), log_level, transparent)?;
            module.setattr("_graphics", graphics)?;

            if !has_existing {
                let hook_code = CString::new(REGISTER_INPUTHOOK_CODE)?;
                py.run(hook_code.as_c_str(), None, None).map_err(|e| {
                    PyRuntimeError::new_err(format!("Failed to register inputhook: {e}"))
                })?;

                let post_code = CString::new(IPYTHON_POST_EXECUTE_CODE)?;
                py.run(post_code.as_c_str(), None, None).map_err(|e| {
                    PyRuntimeError::new_err(format!("Failed to register post-execute hook: {e}"))
                })?;
            }
        }
        _ => {
            let asset_path = get_asset_root()?;
            let graphics =
                Graphics::new(width, height, asset_path.as_str(), log_level, transparent)?;
            module.setattr("_graphics", graphics)?;
        }
    }

    Ok(())
}

const DEFAULT_WIDTH: u32 = 100;
const DEFAULT_HEIGHT: u32 = 100;

/// Whether `run()` has taken over driving frames.
fn run_called(module: &Bound<'_, PyModule>) -> PyResult<bool> {
    match module.getattr("_run_called") {
        Ok(flag) => flag.is_truthy(),
        Err(_) => Ok(false),
    }
}

fn ensure_graphics(module: &Bound<'_, PyModule>) -> PyResult<()> {
    if get_graphics(module)?.is_some() {
        return Ok(());
    }
    create_graphics_context(module, DEFAULT_WIDTH, DEFAULT_HEIGHT, false)
}

macro_rules! graphics {
    ($module:expr) => {{
        ensure_graphics($module)?;
        get_graphics($module)?.expect("ensure_graphics guarantees Some")
    }};
}

fn get_asset_root() -> PyResult<String> {
    if let Ok(val) = env::var("PROCESSING_ASSET_ROOT") {
        return Ok(val);
    }

    Python::attach(|py| {
        let sys = PyModule::import(py, "sys")?;
        let argv: Vec<String> = sys.getattr("argv")?.extract()?;
        let filename = argv.first().map(|s| s.as_str()).unwrap_or("");
        let os = PyModule::import(py, "os")?;
        let path = os.getattr("path")?;

        // in ipython/jupyter argv[0] is weird so we use cwd
        // todo: what is the correct way to get notebook path
        if filename.is_empty() || !path.getattr("isfile")?.call1((filename,))?.is_truthy()? {
            return Ok(os.getattr("getcwd")?.call0()?.to_string());
        }

        let dirname = path.getattr("dirname")?.call1((filename,))?;
        Ok(path.getattr("abspath")?.call1((dirname,))?.to_string())
    })
}

const DETECT_ENV_CODE: &str = include_str!("python/detect_env.py");
const REGISTER_INPUTHOOK_CODE: &str = include_str!("python/register_inputhook.py");
const IPYTHON_POST_EXECUTE_CODE: &str = include_str!("python/ipython_post_execute.py");
const JUPYTER_POST_EXECUTE_CODE: &str = include_str!("python/jupyter_post_execute.py");

fn embedded_asset_root(module: &Bound<'_, PyModule>) -> PyResult<Option<String>> {
    match module.getattr("_asset_root") {
        Ok(attr) if !attr.is_none() => Ok(Some(attr.extract::<String>()?)),
        _ => Ok(None),
    }
}

fn embedded_log_level(module: &Bound<'_, PyModule>) -> PyResult<Option<String>> {
    match module.getattr("_embedded_log_level") {
        Ok(attr) if !attr.is_none() => Ok(Some(attr.extract::<String>()?)),
        _ => Ok(None),
    }
}

fn embedded_hdr(module: &Bound<'_, PyModule>) -> PyResult<bool> {
    match module.getattr("_embedded_hdr") {
        Ok(attr) if !attr.is_none() => attr.is_truthy(),
        _ => Ok(false),
    }
}

fn detect_environment(module: &Bound<'_, PyModule>) -> PyResult<String> {
    let py = module.py();
    if let Ok(flag) = module.getattr("_embedded")
        && flag.is_truthy()?
    {
        return Ok("embedded".to_string());
    }
    let locals = PyDict::new(py);
    let code = CString::new(DETECT_ENV_CODE)?;
    py.run(code.as_c_str(), None, Some(&locals))?;
    locals
        .get_item("_env")?
        .ok_or_else(|| PyRuntimeError::new_err("Failed to detect environment"))?
        .extract()
}

#[pymodule]
pub mod processing_py {
    use super::*;
    use processing::prelude::BlendMode;
    use processing::prelude::constants as c;

    #[pymodule_export]
    use super::Buffer;
    #[pymodule_export]
    use super::Compute;
    #[pymodule_export]
    use super::Font;
    #[pymodule_export]
    use super::Geometry;
    #[pymodule_export]
    use super::Gltf;
    #[pymodule_export]
    use super::Graphics;
    #[pymodule_export]
    use super::Image;
    #[pymodule_export]
    use super::Light;
    #[pymodule_export]
    use super::Material;
    #[pymodule_export]
    use super::PyBlendMode;
    #[pymodule_export]
    use super::Sampler;
    #[pymodule_export]
    use super::Shader;
    #[pymodule_export]
    use super::color::PyColor;
    #[cfg(feature = "cuda")]
    #[pymodule_export]
    use super::cuda::CudaImage;
    #[pymodule_export]
    use super::input::KeyEvent;
    #[pymodule_export]
    use super::input::MouseEvent;
    #[pymodule_export]
    use super::math::PyQuat;
    #[pymodule_export]
    use super::math::PyVec2;
    #[pymodule_export]
    use super::math::PyVec3;
    #[pymodule_export]
    use super::math::PyVec4;
    #[pymodule_export]
    use super::midi::PyMidiMessage;
    #[pymodule_export]
    use super::monitor::Monitor;
    #[pymodule_export]
    use super::particles::Attribute;
    #[pymodule_export]
    use super::particles::AttributeFormat;
    #[pymodule_export]
    use super::particles::Grid;
    #[pymodule_export]
    use super::particles::Particles;
    #[pymodule_export]
    use super::renderer::RendererInfo;
    #[pymodule_export]
    use super::surface::Surface;
    #[pymodule_export]
    use super::svg::Svg;

    #[pymodule_export]
    const ROUND: &str = c::ROUND;
    #[pymodule_export]
    const SQUARE: &str = c::SQUARE;
    #[pymodule_export]
    const PROJECT: &str = c::PROJECT;
    #[pymodule_export]
    const MITER: &str = c::MITER;
    #[pymodule_export]
    const BEVEL: &str = c::BEVEL;
    #[pymodule_export]
    const POLYGON: &str = c::POLYGON;
    #[pymodule_export]
    const POINTS: &str = c::POINTS;
    #[pymodule_export]
    const LINES: &str = c::LINES;
    #[pymodule_export]
    const TRIANGLES: &str = c::TRIANGLES;
    #[pymodule_export]
    const TRIANGLE_FAN: &str = c::TRIANGLE_FAN;
    #[pymodule_export]
    const TRIANGLE_STRIP: &str = c::TRIANGLE_STRIP;
    #[pymodule_export]
    const QUADS: &str = c::QUADS;
    #[pymodule_export]
    const QUAD_STRIP: &str = c::QUAD_STRIP;
    #[pymodule_export]
    const LINE_STRIP: &str = c::LINE_STRIP;
    #[pymodule_export]
    const CORNER: &str = c::CORNER;
    #[pymodule_export]
    const CORNERS: &str = c::CORNERS;
    #[pymodule_export]
    const CENTER: &str = c::CENTER;
    #[pymodule_export]
    const RADIUS: &str = c::RADIUS;
    #[pymodule_export]
    const DIAMETER: &str = c::DIAMETER;
    #[pymodule_export]
    const OPEN: &str = c::OPEN;
    #[pymodule_export]
    const CHORD: &str = c::CHORD;
    #[pymodule_export]
    const PIE: &str = c::PIE;
    #[pymodule_export]
    const LEFT: &str = c::LEFT;
    #[pymodule_export]
    const RIGHT: &str = c::RIGHT;
    #[pymodule_export]
    const TOP: &str = c::TOP;
    #[pymodule_export]
    const BOTTOM: &str = c::BOTTOM;
    #[pymodule_export]
    const BASELINE: &str = c::BASELINE;
    #[pymodule_export]
    const NORMAL: &str = c::NORMAL;
    #[pymodule_export]
    const ITALIC: &str = c::ITALIC;
    #[pymodule_export]
    const BOLD: &str = c::BOLD;
    #[pymodule_export]
    const BOLD_ITALIC: &str = c::BOLD_ITALIC;
    #[pymodule_export]
    const IMAGE: &str = c::IMAGE;
    #[pymodule_export]
    const ENABLE_STROKE_PERSPECTIVE: &str = c::ENABLE_STROKE_PERSPECTIVE;
    #[pymodule_export]
    const DISABLE_STROKE_PERSPECTIVE: &str = c::DISABLE_STROKE_PERSPECTIVE;
    #[pymodule_export]
    const ENABLE_DEPTH_TEST: &str = c::ENABLE_DEPTH_TEST;
    #[pymodule_export]
    const DISABLE_DEPTH_TEST: &str = c::DISABLE_DEPTH_TEST;
    #[pymodule_export]
    const ENABLE_DEPTH_MASK: &str = c::ENABLE_DEPTH_MASK;
    #[pymodule_export]
    const DISABLE_DEPTH_MASK: &str = c::DISABLE_DEPTH_MASK;
    #[pymodule_export]
    const ENABLE_DEPTH_SORT: &str = c::ENABLE_DEPTH_SORT;
    #[pymodule_export]
    const DISABLE_DEPTH_SORT: &str = c::DISABLE_DEPTH_SORT;
    #[pymodule_export]
    const WORD: &str = c::WORD;
    #[pymodule_export]
    const CHAR: &str = c::CHAR;
    #[pymodule_export]
    const RGBA8_SRGB: &str = c::RGBA8_SRGB;
    #[pymodule_export]
    const RGBA8: &str = c::RGBA8;
    #[pymodule_export]
    const RGBA16F: &str = c::RGBA16F;
    #[pymodule_export]
    const RGBA32F: &str = c::RGBA32F;
    #[pymodule_export]
    const R8: &str = c::R8;
    #[pymodule_export]
    const RG8: &str = c::RG8;
    #[pymodule_export]
    const R16F: &str = c::R16F;
    #[pymodule_export]
    const RG16F: &str = c::RG16F;
    #[pymodule_export]
    const R32F: &str = c::R32F;
    #[pymodule_export]
    const RG32F: &str = c::RG32F;
    #[pymodule_export]
    const NEAREST: &str = c::NEAREST;
    #[pymodule_export]
    const CLAMP: &str = c::CLAMP;
    #[pymodule_export]
    const REPEAT: &str = c::REPEAT;
    #[pymodule_export]
    const MIRROR: &str = c::MIRROR;
    #[pymodule_export]
    const RED: &str = c::RED;
    #[pymodule_export]
    const GREEN: &str = c::GREEN;
    #[pymodule_export]
    const BLUE: &str = c::BLUE;
    #[pymodule_export]
    const ALPHA: &str = c::ALPHA;
    #[pymodule_export]
    const LUMINANCE: &str = c::LUMINANCE;
    #[pymodule_export]
    const KEEP: &str = c::KEEP;
    #[pymodule_export]
    const SAME: &str = c::SAME;
    #[pymodule_export]
    const ONE: &str = c::ONE;
    #[pymodule_export]
    const SRGB: &str = c::SRGB;
    #[pymodule_export]
    const LINEAR: &str = c::LINEAR;
    #[pymodule_export]
    const HSL: &str = c::HSL;
    #[pymodule_export]
    const HSV: &str = c::HSV;
    #[pymodule_export]
    const HWB: &str = c::HWB;
    #[pymodule_export]
    const OKLAB: &str = c::OKLAB;
    #[pymodule_export]
    const OKLCH: &str = c::OKLCH;
    #[pymodule_export]
    const LAB: &str = c::LAB;
    #[pymodule_export]
    const LCH: &str = c::LCH;
    #[pymodule_export]
    const XYZ: &str = c::XYZ;
    #[pymodule_export]
    const RGB: &str = c::RGB;
    #[pymodule_export]
    const HSB: &str = c::HSB;
    #[pymodule_export]
    const ARROW: &str = c::ARROW;
    #[pymodule_export]
    const CROSS: &str = c::CROSS;
    #[pymodule_export]
    const HAND: &str = c::HAND;
    #[pymodule_export]
    const MOVE: &str = c::MOVE;
    #[pymodule_export]
    const TEXT: &str = c::TEXT;
    #[pymodule_export]
    const WAIT: &str = c::WAIT;
    #[pymodule_export]
    const PBR_NEUTRAL: &str = c::PBR_NEUTRAL;
    #[pymodule_export]
    const AGX: &str = c::AGX;
    #[pymodule_export]
    const ACES: &str = c::ACES;
    #[pymodule_export]
    const TONY_MC_MAPFACE: &str = c::TONY_MC_MAPFACE;
    #[pymodule_export]
    const BLENDER_FILMIC: &str = c::BLENDER_FILMIC;
    #[pymodule_export]
    const REINHARD: &str = c::REINHARD;
    #[pymodule_export]
    const REINHARD_LUMINANCE: &str = c::REINHARD_LUMINANCE;
    #[pymodule_export]
    const SOMEWHAT_BORING_DISPLAY_TRANSFORM: &str = c::SOMEWHAT_BORING_DISPLAY_TRANSFORM;
    #[pymodule_export]
    const MAP: &str = c::MAP;
    #[pymodule_export]
    const COMBINE: &str = c::COMBINE;
    #[pymodule_export]
    const MIX: &str = c::MIX;
    #[pymodule_export]
    const LOOKUP: &str = c::LOOKUP;
    #[pymodule_export]
    const REDUCE: &str = c::REDUCE;
    #[pymodule_export]
    const EXTRACT: &str = c::EXTRACT;
    #[pymodule_export]
    const PACK: &str = c::PACK;
    #[pymodule_export]
    const GENERATE: &str = c::GENERATE;
    #[pymodule_export]
    const AFFINE: &str = c::AFFINE;
    #[pymodule_export]
    const ABS: &str = c::ABS;
    #[pymodule_export]
    const NEGATE: &str = c::NEGATE;
    #[pymodule_export]
    const FLOOR: &str = c::FLOOR;
    #[pymodule_export]
    const SQRT: &str = c::SQRT;
    #[pymodule_export]
    const NORMALIZE: &str = c::NORMALIZE;
    #[pymodule_export]
    const LIMIT: &str = c::LIMIT;
    #[pymodule_export]
    const GREATER: &str = c::GREATER;
    #[pymodule_export]
    const LESS: &str = c::LESS;
    #[pymodule_export]
    const GEQ: &str = c::GEQ;
    #[pymodule_export]
    const LEQ: &str = c::LEQ;
    #[pymodule_export]
    const EQ: &str = c::EQ;
    #[pymodule_export]
    const NEQ: &str = c::NEQ;
    #[pymodule_export]
    const SUB: &str = c::SUB;
    #[pymodule_export]
    const MUL: &str = c::MUL;
    #[pymodule_export]
    const DIV: &str = c::DIV;
    #[pymodule_export]
    const POW: &str = c::POW;
    #[pymodule_export]
    const LENGTH: &str = c::LENGTH;
    #[pymodule_export]
    const SUM: &str = c::SUM;
    #[pymodule_export]
    const SUMSQ: &str = c::SUMSQ;
    #[pymodule_export]
    const MEAN: &str = c::MEAN;
    #[pymodule_export]
    const MIN: &str = c::MIN;
    #[pymodule_export]
    const MAX: &str = c::MAX;
    #[pymodule_export]
    const UNIFORM: &str = c::UNIFORM;
    #[pymodule_export]
    const SIGNED: &str = c::SIGNED;
    #[pymodule_export]
    const GAUSSIAN: &str = c::GAUSSIAN;
    #[pymodule_export]
    const NEIGHBOR: &str = c::NEIGHBOR;
    #[pymodule_export]
    const FIND_NEIGHBORS: &str = c::FIND_NEIGHBORS;
    #[pymodule_export]
    const COUNT: &str = c::COUNT;
    #[pymodule_export]
    const DENSITY: &str = c::DENSITY;
    #[pymodule_export]
    const CONSTANT: &str = c::CONSTANT;
    #[pymodule_export]
    const SMOOTHSTEP: &str = c::SMOOTHSTEP;
    #[pymodule_export]
    const QUADRATIC: &str = c::QUADRATIC;
    #[pymodule_export]
    const CUBIC: &str = c::CUBIC;
    #[pymodule_export]
    const INVERSE: &str = c::INVERSE;
    #[pymodule_export]
    const INVERSE_SQUARE: &str = c::INVERSE_SQUARE;
    #[pymodule_export]
    const NOISE: &str = c::NOISE;
    #[pymodule_export]
    const TRANSFORM: &str = c::TRANSFORM;
    #[pymodule_export]
    const ATTRACT: &str = c::ATTRACT;
    #[pymodule_export]
    const DRAG: &str = c::DRAG;
    #[pymodule_export]
    const VORTEX: &str = c::VORTEX;
    #[pymodule_export]
    const FORCE: &str = c::FORCE;
    #[pymodule_export]
    const INTEGRATE: &str = c::INTEGRATE;
    #[pymodule_export]
    const AGE: &str = c::AGE;
    #[pymodule_export]
    const IMPULSE: &str = c::IMPULSE;
    #[pymodule_export]
    const ORIENT: &str = c::ORIENT;
    #[pymodule_export]
    const FIELD: &str = c::FIELD;
    #[pymodule_export]
    const BOUNDS_SPHERE: &str = c::BOUNDS_SPHERE;
    #[pymodule_export]
    const BOUNDS_BOX: &str = c::BOUNDS_BOX;
    #[pymodule_export]
    const SCATTER_SURFACE: &str = c::SCATTER_SURFACE;
    #[pymodule_export]
    const SCATTER_VOLUME: &str = c::SCATTER_VOLUME;
    #[pymodule_export]
    const POSITION: &str = c::POSITION;
    #[pymodule_export]
    const VELOCITY: &str = c::VELOCITY;
    #[pymodule_export]
    const COLOR: &str = c::COLOR;
    #[pymodule_export]
    const UV: &str = c::UV;
    #[pymodule_export]
    const ROTATION: &str = c::ROTATION;
    #[pymodule_export]
    const SCALE: &str = c::SCALE;
    #[pymodule_export]
    const LIFE: &str = c::LIFE;
    #[pymodule_export]
    const CLOSE: bool = c::CLOSE;
    #[pymodule_export]
    const PI: f32 = c::PI;
    #[pymodule_export]
    const TWO_PI: f32 = c::TWO_PI;
    #[pymodule_export]
    const HALF_PI: f32 = c::HALF_PI;
    #[pymodule_export]
    const QUARTER_PI: f32 = c::QUARTER_PI;
    #[pymodule_export]
    const THIRD_PI: f32 = c::THIRD_PI;
    #[pymodule_export]
    const TAU: f32 = c::TAU;
    #[pymodule_export]
    const DEG_TO_RAD: f32 = c::DEG_TO_RAD;
    #[pymodule_export]
    const RAD_TO_DEG: f32 = c::RAD_TO_DEG;
    #[pymodule_export]
    const EPSILON: f32 = c::EPSILON;
    #[pymodule_export]
    const MAX_FLOAT: f32 = c::MAX_FLOAT;
    #[pymodule_export]
    const MIN_FLOAT: f32 = c::MIN_FLOAT;
    #[pymodule_export]
    const MAX_INT: i32 = c::MAX_INT;
    #[pymodule_export]
    const MIN_INT: i32 = c::MIN_INT;
    #[pymodule_export]
    const KEY_A: u32 = c::KEY_A;
    #[pymodule_export]
    const KEY_B: u32 = c::KEY_B;
    #[pymodule_export]
    const KEY_C: u32 = c::KEY_C;
    #[pymodule_export]
    const KEY_D: u32 = c::KEY_D;
    #[pymodule_export]
    const KEY_E: u32 = c::KEY_E;
    #[pymodule_export]
    const KEY_F: u32 = c::KEY_F;
    #[pymodule_export]
    const KEY_G: u32 = c::KEY_G;
    #[pymodule_export]
    const KEY_H: u32 = c::KEY_H;
    #[pymodule_export]
    const KEY_I: u32 = c::KEY_I;
    #[pymodule_export]
    const KEY_J: u32 = c::KEY_J;
    #[pymodule_export]
    const KEY_K: u32 = c::KEY_K;
    #[pymodule_export]
    const KEY_L: u32 = c::KEY_L;
    #[pymodule_export]
    const KEY_M: u32 = c::KEY_M;
    #[pymodule_export]
    const KEY_N: u32 = c::KEY_N;
    #[pymodule_export]
    const KEY_O: u32 = c::KEY_O;
    #[pymodule_export]
    const KEY_P: u32 = c::KEY_P;
    #[pymodule_export]
    const KEY_Q: u32 = c::KEY_Q;
    #[pymodule_export]
    const KEY_R: u32 = c::KEY_R;
    #[pymodule_export]
    const KEY_S: u32 = c::KEY_S;
    #[pymodule_export]
    const KEY_T: u32 = c::KEY_T;
    #[pymodule_export]
    const KEY_U: u32 = c::KEY_U;
    #[pymodule_export]
    const KEY_V: u32 = c::KEY_V;
    #[pymodule_export]
    const KEY_W: u32 = c::KEY_W;
    #[pymodule_export]
    const KEY_X: u32 = c::KEY_X;
    #[pymodule_export]
    const KEY_Y: u32 = c::KEY_Y;
    #[pymodule_export]
    const KEY_Z: u32 = c::KEY_Z;
    #[pymodule_export]
    const KEY_0: u32 = c::KEY_0;
    #[pymodule_export]
    const KEY_1: u32 = c::KEY_1;
    #[pymodule_export]
    const KEY_2: u32 = c::KEY_2;
    #[pymodule_export]
    const KEY_3: u32 = c::KEY_3;
    #[pymodule_export]
    const KEY_4: u32 = c::KEY_4;
    #[pymodule_export]
    const KEY_5: u32 = c::KEY_5;
    #[pymodule_export]
    const KEY_6: u32 = c::KEY_6;
    #[pymodule_export]
    const KEY_7: u32 = c::KEY_7;
    #[pymodule_export]
    const KEY_8: u32 = c::KEY_8;
    #[pymodule_export]
    const KEY_9: u32 = c::KEY_9;
    #[pymodule_export]
    const SPACE: u32 = c::SPACE;
    #[pymodule_export]
    const QUOTE: u32 = c::QUOTE;
    #[pymodule_export]
    const COMMA: u32 = c::COMMA;
    #[pymodule_export]
    const MINUS: u32 = c::MINUS;
    #[pymodule_export]
    const PERIOD: u32 = c::PERIOD;
    #[pymodule_export]
    const SLASH: u32 = c::SLASH;
    #[pymodule_export]
    const SEMICOLON: u32 = c::SEMICOLON;
    #[pymodule_export]
    const EQUAL: u32 = c::EQUAL;
    #[pymodule_export]
    const BRACKET_LEFT: u32 = c::BRACKET_LEFT;
    #[pymodule_export]
    const BACKSLASH: u32 = c::BACKSLASH;
    #[pymodule_export]
    const BRACKET_RIGHT: u32 = c::BRACKET_RIGHT;
    #[pymodule_export]
    const BACKQUOTE: u32 = c::BACKQUOTE;
    #[pymodule_export]
    const ESCAPE: u32 = c::ESCAPE;
    #[pymodule_export]
    const ESC: u32 = c::ESC;
    #[pymodule_export]
    const ENTER: u32 = c::ENTER;
    #[pymodule_export]
    const RETURN: u32 = c::RETURN;
    #[pymodule_export]
    const TAB: u32 = c::TAB;
    #[pymodule_export]
    const BACKSPACE: u32 = c::BACKSPACE;
    #[pymodule_export]
    const INSERT: u32 = c::INSERT;
    #[pymodule_export]
    const DELETE: u32 = c::DELETE;
    #[pymodule_export]
    const UP_ARROW: u32 = c::UP_ARROW;
    #[pymodule_export]
    const DOWN_ARROW: u32 = c::DOWN_ARROW;
    #[pymodule_export]
    const LEFT_ARROW: u32 = c::LEFT_ARROW;
    #[pymodule_export]
    const RIGHT_ARROW: u32 = c::RIGHT_ARROW;
    #[pymodule_export]
    const PAGE_UP: u32 = c::PAGE_UP;
    #[pymodule_export]
    const PAGE_DOWN: u32 = c::PAGE_DOWN;
    #[pymodule_export]
    const HOME: u32 = c::HOME;
    #[pymodule_export]
    const END: u32 = c::END;
    #[pymodule_export]
    const CAPS_LOCK: u32 = c::CAPS_LOCK;
    #[pymodule_export]
    const SCROLL_LOCK: u32 = c::SCROLL_LOCK;
    #[pymodule_export]
    const NUM_LOCK: u32 = c::NUM_LOCK;
    #[pymodule_export]
    const PRINT_SCREEN: u32 = c::PRINT_SCREEN;
    #[pymodule_export]
    const PAUSE: u32 = c::PAUSE;
    #[pymodule_export]
    const CONTEXT_MENU: u32 = c::CONTEXT_MENU;
    #[pymodule_export]
    const SHIFT: u32 = c::SHIFT;
    #[pymodule_export]
    const CONTROL: u32 = c::CONTROL;
    #[pymodule_export]
    const ALT: u32 = c::ALT;
    #[pymodule_export]
    const SUPER: u32 = c::SUPER;
    #[pymodule_export]
    const SHIFT_LEFT: u32 = c::SHIFT_LEFT;
    #[pymodule_export]
    const CONTROL_LEFT: u32 = c::CONTROL_LEFT;
    #[pymodule_export]
    const ALT_LEFT: u32 = c::ALT_LEFT;
    #[pymodule_export]
    const SUPER_LEFT: u32 = c::SUPER_LEFT;
    #[pymodule_export]
    const SHIFT_RIGHT: u32 = c::SHIFT_RIGHT;
    #[pymodule_export]
    const CONTROL_RIGHT: u32 = c::CONTROL_RIGHT;
    #[pymodule_export]
    const ALT_RIGHT: u32 = c::ALT_RIGHT;
    #[pymodule_export]
    const SUPER_RIGHT: u32 = c::SUPER_RIGHT;
    #[pymodule_export]
    const F1: u32 = c::F1;
    #[pymodule_export]
    const F2: u32 = c::F2;
    #[pymodule_export]
    const F3: u32 = c::F3;
    #[pymodule_export]
    const F4: u32 = c::F4;
    #[pymodule_export]
    const F5: u32 = c::F5;
    #[pymodule_export]
    const F6: u32 = c::F6;
    #[pymodule_export]
    const F7: u32 = c::F7;
    #[pymodule_export]
    const F8: u32 = c::F8;
    #[pymodule_export]
    const F9: u32 = c::F9;
    #[pymodule_export]
    const F10: u32 = c::F10;
    #[pymodule_export]
    const F11: u32 = c::F11;
    #[pymodule_export]
    const F12: u32 = c::F12;
    #[pymodule_export]
    const F13: u32 = c::F13;
    #[pymodule_export]
    const F14: u32 = c::F14;
    #[pymodule_export]
    const F15: u32 = c::F15;
    #[pymodule_export]
    const F16: u32 = c::F16;
    #[pymodule_export]
    const F17: u32 = c::F17;
    #[pymodule_export]
    const F18: u32 = c::F18;
    #[pymodule_export]
    const F19: u32 = c::F19;
    #[pymodule_export]
    const F20: u32 = c::F20;
    #[pymodule_export]
    const F21: u32 = c::F21;
    #[pymodule_export]
    const F22: u32 = c::F22;
    #[pymodule_export]
    const F23: u32 = c::F23;
    #[pymodule_export]
    const F24: u32 = c::F24;
    #[pymodule_export]
    const F25: u32 = c::F25;
    #[pymodule_export]
    const NUMPAD_0: u32 = c::NUMPAD_0;
    #[pymodule_export]
    const NUMPAD_1: u32 = c::NUMPAD_1;
    #[pymodule_export]
    const NUMPAD_2: u32 = c::NUMPAD_2;
    #[pymodule_export]
    const NUMPAD_3: u32 = c::NUMPAD_3;
    #[pymodule_export]
    const NUMPAD_4: u32 = c::NUMPAD_4;
    #[pymodule_export]
    const NUMPAD_5: u32 = c::NUMPAD_5;
    #[pymodule_export]
    const NUMPAD_6: u32 = c::NUMPAD_6;
    #[pymodule_export]
    const NUMPAD_7: u32 = c::NUMPAD_7;
    #[pymodule_export]
    const NUMPAD_8: u32 = c::NUMPAD_8;
    #[pymodule_export]
    const NUMPAD_9: u32 = c::NUMPAD_9;
    #[pymodule_export]
    const NUMPAD_DECIMAL: u32 = c::NUMPAD_DECIMAL;
    #[pymodule_export]
    const NUMPAD_DIVIDE: u32 = c::NUMPAD_DIVIDE;
    #[pymodule_export]
    const NUMPAD_MULTIPLY: u32 = c::NUMPAD_MULTIPLY;
    #[pymodule_export]
    const NUMPAD_SUBTRACT: u32 = c::NUMPAD_SUBTRACT;
    #[pymodule_export]
    const NUMPAD_ADD: u32 = c::NUMPAD_ADD;
    #[pymodule_export]
    const NUMPAD_ENTER: u32 = c::NUMPAD_ENTER;
    #[pymodule_export]
    const NUMPAD_EQUAL: u32 = c::NUMPAD_EQUAL;
    #[pymodule_export]
    const INVERT: u8 = crate::filter::INVERT_U8;
    #[pymodule_export]
    const GRAY: u8 = crate::filter::GRAY_U8;
    #[pymodule_export]
    const THRESHOLD: u8 = crate::filter::THRESHOLD_U8;
    #[pymodule_export]
    const POSTERIZE: u8 = crate::filter::POSTERIZE_U8;
    #[pymodule_export]
    const BLUR: u8 = crate::filter::BLUR_U8;
    #[pymodule_export]
    const ERODE: u8 = crate::filter::ERODE_U8;
    #[pymodule_export]
    const DILATE: u8 = crate::filter::DILATE_U8;
    #[cfg(feature = "video")]
    #[pymodule_export]
    const H264: u8 = crate::video::H264;
    #[cfg(feature = "video")]
    #[pymodule_export]
    const HEVC: u8 = crate::video::HEVC;
    #[cfg(feature = "video")]
    #[pymodule_export]
    const VP9: u8 = crate::video::VP9;
    #[cfg(feature = "video")]
    #[pymodule_export]
    const AV1: u8 = crate::video::AV1;
    #[pymodule_export]
    const BLEND: PyBlendMode = PyBlendMode::from_preset(BlendMode::Blend);
    #[pymodule_export]
    const ADD: PyBlendMode = PyBlendMode::from_preset(BlendMode::Add);
    #[pymodule_export]
    const SUBTRACT: PyBlendMode = PyBlendMode::from_preset(BlendMode::Subtract);
    #[pymodule_export]
    const DARKEST: PyBlendMode = PyBlendMode::from_preset(BlendMode::Darkest);
    #[pymodule_export]
    const LIGHTEST: PyBlendMode = PyBlendMode::from_preset(BlendMode::Lightest);
    #[pymodule_export]
    const DIFFERENCE: PyBlendMode = PyBlendMode::from_preset(BlendMode::Difference);
    #[pymodule_export]
    const EXCLUSION: PyBlendMode = PyBlendMode::from_preset(BlendMode::Exclusion);
    #[pymodule_export]
    const MULTIPLY: PyBlendMode = PyBlendMode::from_preset(BlendMode::Multiply);
    #[pymodule_export]
    const SCREEN: PyBlendMode = PyBlendMode::from_preset(BlendMode::Screen);
    #[pymodule_export]
    const REPLACE: PyBlendMode = PyBlendMode::from_preset(BlendMode::Replace);
    #[pymodule_export]
    const OPAQUE: PyBlendMode = PyBlendMode::from_preset(BlendMode::Opaque);
    #[pymodule_export]
    const PREMULTIPLIED: PyBlendMode = PyBlendMode::from_preset(BlendMode::Premultiplied);

    #[pymodule_init]
    fn init(py: Python<'_>) -> PyResult<()> {
        if processing_render::ci::enabled() {
            PyModule::import(py, "random")?.call_method1("seed", (0,))?;
        }
        Ok(())
    }

    #[pymodule]
    mod _dmx {
        #[pymodule_export]
        use crate::dmx::ArtNet;
        #[pymodule_export]
        use crate::dmx::Dmx;
        #[pymodule_export]
        use crate::dmx::Sacn;
    }

    #[pymodule]
    mod _osc {
        #[pymodule_export]
        use crate::osc::Osc;
        #[pymodule_export]
        use crate::osc::PyOscMessage;
    }

    #[pymodule]
    mod _serial {
        #[pymodule_export]
        use crate::serial::Serial;
        #[pymodule_export]
        use crate::serial::SerialIterator;
    }

    #[pymodule]
    mod math {
        use super::*;

        #[pymodule_export]
        use crate::math::PyAffine2;
        #[pymodule_export]
        use crate::math::PyMat2;
        #[pymodule_export]
        use crate::math::PyQuat;
        #[pymodule_export]
        use crate::math::PyVec2;
        #[pymodule_export]
        use crate::math::PyVec3;
        #[pymodule_export]
        use crate::math::PyVec4;
        #[pymodule_export]
        use crate::math::PyVecIter;

        #[pyfunction]
        #[pyo3(signature = (*args))]
        fn vec2(args: &Bound<'_, PyTuple>) -> PyResult<PyVec2> {
            PyVec2::py_new(args)
        }

        #[pyfunction]
        #[pyo3(signature = (*args))]
        fn vec3(args: &Bound<'_, PyTuple>) -> PyResult<PyVec3> {
            PyVec3::py_new(args)
        }

        #[pyfunction]
        #[pyo3(signature = (*args))]
        fn vec4(args: &Bound<'_, PyTuple>) -> PyResult<PyVec4> {
            PyVec4::py_new(args)
        }

        #[pyfunction]
        #[pyo3(signature = (*args))]
        fn quat(args: &Bound<'_, PyTuple>) -> PyResult<PyQuat> {
            PyQuat::py_new(args)
        }
    }

    // top-level so `from processing_py import *` exposes hsva/srgb/etc. directly;
    // a `color` submodule would clash with the `color()` function

    #[pyfunction]
    fn color_hex(s: &str) -> PyResult<PyColor> {
        PyColor::hex(s)
    }

    #[pyfunction]
    #[pyo3(signature = (r, g, b, a=1.0))]
    fn srgb(r: f32, g: f32, b: f32, a: f32) -> PyColor {
        PyColor::srgb(r, g, b, a)
    }

    #[pyfunction]
    #[pyo3(signature = (r, g, b, a=1.0))]
    fn linear_rgb(r: f32, g: f32, b: f32, a: f32) -> PyColor {
        PyColor::linear(r, g, b, a)
    }

    #[pyfunction]
    #[pyo3(signature = (h, s, l, a=1.0))]
    fn hsla(h: f32, s: f32, l: f32, a: f32) -> PyColor {
        PyColor::hsla(h, s, l, a)
    }

    #[pyfunction]
    #[pyo3(signature = (h, s, v, a=1.0))]
    fn hsva(h: f32, s: f32, v: f32, a: f32) -> PyColor {
        PyColor::hsva(h, s, v, a)
    }

    #[pyfunction]
    #[pyo3(signature = (h, w, b, a=1.0))]
    fn hwba(h: f32, w: f32, b: f32, a: f32) -> PyColor {
        PyColor::hwba(h, w, b, a)
    }

    #[pyfunction]
    #[pyo3(signature = (l, a_axis, b_axis, alpha=1.0))]
    fn oklab(l: f32, a_axis: f32, b_axis: f32, alpha: f32) -> PyColor {
        PyColor::oklab(l, a_axis, b_axis, alpha)
    }

    #[pyfunction]
    #[pyo3(signature = (l, c, h, a=1.0))]
    fn oklch(l: f32, c: f32, h: f32, a: f32) -> PyColor {
        PyColor::oklch(l, c, h, a)
    }

    #[pyfunction]
    #[pyo3(signature = (l, a_axis, b_axis, alpha=1.0))]
    fn lab(l: f32, a_axis: f32, b_axis: f32, alpha: f32) -> PyColor {
        PyColor::lab(l, a_axis, b_axis, alpha)
    }

    #[pyfunction]
    #[pyo3(signature = (l, c, h, a=1.0))]
    fn lch(l: f32, c: f32, h: f32, a: f32) -> PyColor {
        PyColor::lch(l, c, h, a)
    }

    #[pyfunction]
    #[pyo3(signature = (x, y, z, a=1.0))]
    fn xyz(x: f32, y: f32, z: f32, a: f32) -> PyColor {
        PyColor::xyz(x, y, z, a)
    }

    #[cfg(feature = "webcam")]
    #[pymodule_export]
    use super::webcam::Webcam;

    #[cfg(feature = "video")]
    #[pymodule_export]
    use super::video::{Recorder, Video};

    #[pyfunction]
    #[pyo3(pass_module)]
    fn load_gltf(module: &Bound<'_, PyModule>, path: &str) -> PyResult<Gltf> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        let entity = ::processing::prelude::gltf_load(graphics.entity, path)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Gltf::from_entity(entity))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _poll_events(module: &Bound<'_, PyModule>) -> PyResult<bool> {
        let Some(mut graphics) = get_graphics_mut(module)? else {
            return Ok(true);
        };
        Ok(graphics.surface.poll_events())
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _begin_draw(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).begin_draw()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _end_draw(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).end_draw()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _present(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).present()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _readback_png(module: &Bound<'_, PyModule>) -> PyResult<Option<Vec<u8>>> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(None);
        };
        graphics.readback_png().map(Some)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn flush(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).flush()
    }

    #[cfg(feature = "cuda")]
    #[pyfunction]
    #[pyo3(pass_module)]
    fn cuda(module: &Bound<'_, PyModule>) -> PyResult<crate::cuda::CudaImage> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.cuda()
    }

    #[cfg(feature = "cuda")]
    #[pyfunction]
    #[pyo3(pass_module)]
    fn update_graphics_from(
        module: &Bound<'_, PyModule>,
        obj: &Bound<'_, pyo3::PyAny>,
    ) -> PyResult<()> {
        graphics!(module).update_from(obj)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _tick(module: &Bound<'_, PyModule>, ns: &Bound<'_, PyAny>) -> PyResult<()> {
        if get_graphics(module)?.is_none() {
            return Ok(());
        }
        sync_globals(module, ns)?;
        dispatch_event_callbacks(module, ns)?;
        Ok(())
    }

    /// Register an embedding host. From now on `size()` allocates an offscreen
    /// canvas instead of opening a window, `run()` is a no-op, and the host is
    /// expected to drive frames itself with `_tick()` + `_host_frame()` and to
    /// read the canvas back.
    #[pyfunction]
    #[pyo3(pass_module, signature = (asset_root=None, *, hdr=false, log_level=None))]
    fn _embed(
        module: &Bound<'_, PyModule>,
        asset_root: Option<&str>,
        hdr: bool,
        log_level: Option<&str>,
    ) -> PyResult<()> {
        let py = module.py();
        module.setattr("_embedded", true)?;
        match asset_root {
            Some(root) => module.setattr("_asset_root", root)?,
            None => module.setattr("_asset_root", py.None())?,
        }
        module.setattr("_embedded_hdr", hdr)?;
        match log_level {
            Some(level) => module.setattr("_embedded_log_level", level)?,
            None => module.setattr("_embedded_log_level", py.None())?,
        }
        Ok(())
    }

    #[pymodule_export]
    use super::host::SketchContext;

    #[pyfunction]
    fn _context_new() -> host::SketchContext {
        host::context_new()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _context_enter(
        module: &Bound<'_, PyModule>,
        ctx: &Bound<'_, host::SketchContext>,
    ) -> PyResult<()> {
        host::context_enter(module, &mut ctx.borrow_mut())
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _context_exit(
        module: &Bound<'_, PyModule>,
        ctx: &Bound<'_, host::SketchContext>,
    ) -> PyResult<()> {
        host::context_exit(module, &mut ctx.borrow_mut())
    }

    /// Read a canvas back: `(bytes, width, height, format)`, rows top-first.
    #[pyfunction]
    fn _host_readback(
        py: Python<'_>,
        graphics: u64,
    ) -> PyResult<(Bound<'_, pyo3::types::PyBytes>, u32, u32, &'static str)> {
        host::readback(py, graphics)
    }

    #[pyfunction]
    fn _host_mouse_move(surface: u64, x: f32, y: f32) -> PyResult<()> {
        host::mouse_move(surface, x, y)
    }

    /// `button`: 0 left, 1 middle, 2 right.
    #[pyfunction]
    fn _host_mouse_button(surface: u64, button: u8, pressed: bool) -> PyResult<()> {
        host::mouse_button(surface, button, pressed)
    }

    #[pyfunction]
    fn _host_scroll(surface: u64, x: f32, y: f32) -> PyResult<()> {
        host::scroll(surface, x, y)
    }

    #[pyfunction]
    fn _host_input_flush() -> PyResult<()> {
        host::flush_input()
    }

    #[pyfunction]
    fn _host_image_update(image: u64, data: &Bound<'_, PyAny>) -> PyResult<()> {
        host::image_update(image, data)
    }

    #[pyfunction]
    fn _host_particles_capacity(particles: u64) -> PyResult<u32> {
        host::capacity(particles)
    }

    /// `[(name, components, buffer_bits)]` for every attribute buffer.
    #[pyfunction]
    fn _host_particles_attributes(particles: u64) -> PyResult<Vec<(String, u32, u64)>> {
        host::attributes(particles)
    }

    /// The buffer for attribute `name` (created if missing), as raw bits.
    #[pyfunction]
    fn _host_particles_buffer(particles: u64, name: String, components: u32) -> PyResult<u64> {
        host::attribute_buffer(particles, name, components)
    }

    #[pyfunction]
    fn _host_buffer_read(py: Python<'_>, buffer: u64) -> PyResult<Bound<'_, pyo3::types::PyBytes>> {
        host::read_buffer(py, buffer)
    }

    #[pyfunction]
    fn _host_buffer_write(buffer: u64, data: &Bound<'_, PyAny>) -> PyResult<()> {
        host::write_buffer(buffer, data)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn _ensure_graphics(module: &Bound<'_, PyModule>) -> PyResult<()> {
        ensure_graphics(module)
    }

    /// Runs the sketch's `setup()` and keeps the model it returns for later frames.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn _host_setup(module: &Bound<'_, PyModule>, ns: &Bound<'_, PyAny>) -> PyResult<()> {
        match ns.get_item("setup") {
            Ok(setup) => model::setup(module, &setup, ns.get_item("draw").ok().as_ref()),
            Err(_) => model::clear(module),
        }
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (ns, force=false))]
    fn _host_frame(
        module: &Bound<'_, PyModule>,
        ns: &Bound<'_, PyAny>,
        force: bool,
    ) -> PyResult<bool> {
        let py = module.py();
        ensure_graphics(module)?;

        let should_draw = force
            || LOOP_STATE.with(|s| {
                let state = s.get();
                state.looping || state.redraw_requested
            });
        if !should_draw {
            return Ok(false);
        }

        processing::prelude::advance_frame_count()
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

        let windows = collect_windows(module)?;
        for wg in &windows {
            wg.bind(py).borrow().begin_draw()?;
        }
        sync_globals(module, ns)?;
        let draw_result = match ns.get_item("draw") {
            Ok(draw) if draw.is_callable() => model::draw(module, &draw),
            _ => Ok(()),
        };
        // Finish the frame even when draw() raised
        for wg in &windows {
            wg.bind(py).borrow().end_draw()?;
        }
        draw_result?;

        update_loop_state(|s| s.redraw_requested = false);
        Ok(true)
    }

    #[pyfunction]
    fn redraw() -> PyResult<()> {
        update_loop_state(|s| {
            if !s.looping {
                s.redraw_requested = true;
            }
        });
        Ok(())
    }

    #[pyfunction]
    #[pyo3(name = "loop")]
    fn loop_() -> PyResult<()> {
        update_loop_state(|s| s.looping = true);
        Ok(())
    }

    #[pyfunction]
    fn no_loop() -> PyResult<()> {
        update_loop_state(|s| s.looping = false);
        Ok(())
    }

    /// The write counts of the object with this id and everything it reads from.
    #[pyfunction]
    fn _changes(id: u64) -> PyResult<Vec<(u64, u64)>> {
        let entity = bevy::prelude::Entity::try_from_bits(id).ok_or_else(|| {
            pyo3::exceptions::PyValueError::new_err(format!("{id} is not an object id"))
        })?;
        Ok(processing_render::changes(entity)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?
            .into_iter()
            .map(|(entity, count)| (entity.to_bits(), count))
            .collect())
    }

    /// The built-in WESL packages as `{package: {relative path: source}}`.
    #[pyfunction]
    fn _shader_packages(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
        let packages = PyDict::new(py);
        for package in processing_render::material::custom::shader_packages() {
            let files = PyDict::new(py);
            for (path, contents) in package.files {
                files.set_item(path, contents)?;
            }
            packages.set_item(package.name, files)?;
        }
        Ok(packages)
    }

    /// Ends `run()` once the current `draw()` returns. Processing's `exit()`,
    /// renamed so it doesn't shadow Python's builtin.
    #[pyfunction]
    fn exit_sketch() -> PyResult<()> {
        update_loop_state(|s| s.exit_requested = true);
        Ok(())
    }

    /// `frame_rate()` returns the measured frames per second. `frame_rate(fps)`
    /// caps how fast `run()` draws (the display's vsync still applies above it).
    #[pyfunction]
    #[pyo3(signature = (fps=None))]
    fn frame_rate(py: Python<'_>, fps: Option<f32>) -> PyResult<Py<PyAny>> {
        match fps {
            Some(fps) if fps > 0.0 => {
                let interval = std::time::Duration::from_secs_f32(1.0 / fps);
                update_loop_state(|s| s.frame_interval = Some(interval));
                Ok(py.None())
            }
            Some(fps) => Err(pyo3::exceptions::PyValueError::new_err(format!(
                "frame_rate must be positive, got {fps}"
            ))),
            None => {
                let rate = processing::prelude::frame_rate()
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                Ok(rate.into_pyobject(py)?.into_any().unbind())
            }
        }
    }

    /// Milliseconds since the sketch started.
    #[pyfunction]
    fn millis() -> PyResult<u64> {
        let elapsed = processing::prelude::elapsed_time()
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok((elapsed as f64 * 1000.0) as u64)
    }

    /// Processing's Perlin noise, in [0, 1).
    #[pyfunction]
    #[pyo3(signature = (x, y=0.0, z=0.0))]
    fn noise(x: f32, y: f32, z: f32) -> f32 {
        super::NOISE.with(|n| n.borrow().get(x, y, z))
    }

    /// `octaves` (default 4) and `falloff` (default 0.5) per octave.
    #[pyfunction]
    #[pyo3(signature = (octaves, falloff=None))]
    fn noise_detail(octaves: i32, falloff: Option<f32>) {
        super::NOISE.with(|n| n.borrow_mut().detail(octaves, falloff));
    }

    /// Any number; equal whole numbers seed alike (`5` and `5.0`).
    #[pyfunction]
    fn noise_seed(seed: &Bound<'_, PyAny>) -> PyResult<()> {
        let seed = if let Ok(seed) = seed.extract::<i64>() {
            seed as u64
        } else if let Ok(seed) = seed.extract::<u64>() {
            seed
        } else {
            let seed = seed.extract::<f64>()?;
            if seed.fract() == 0.0 && seed.abs() < i64::MAX as f64 {
                seed as i64 as u64
            } else {
                seed.to_bits()
            }
        };
        super::NOISE.with(|n| n.borrow_mut().seed(seed));
        Ok(())
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (kind=processing::prelude::constants::ARROW))]
    fn cursor(module: &Bound<'_, PyModule>, kind: &str) -> PyResult<()> {
        graphics!(module).cursor(kind)
    }

    /// Hands a dialog's answer to the sketch: returned, and passed to `callback` if there is one.
    fn selected(
        module: &Bound<'_, PyModule>,
        path: Option<std::path::PathBuf>,
        callback: Option<Bound<'_, PyAny>>,
    ) -> PyResult<Option<String>> {
        let path = path.map(|path| path.to_string_lossy().into_owned());
        if let Some(callback) = callback {
            model::selected(module, &callback, path.clone())?;
        }
        Ok(path)
    }

    /// Asks for a file to open and returns its path, or `None` if the dialog is cancelled.
    #[pyfunction]
    #[pyo3(pass_module, signature = (prompt="Select a file", callback=None, *, folder=None))]
    fn select_input(
        module: &Bound<'_, PyModule>,
        prompt: &str,
        callback: Option<Bound<'_, PyAny>>,
        folder: Option<std::path::PathBuf>,
    ) -> PyResult<Option<String>> {
        let path = processing_glfw::desktop::select_input(prompt, folder.as_deref());
        selected(module, path, callback)
    }

    /// Asks where to save a file and returns the path, or `None` if the dialog is cancelled.
    #[pyfunction]
    #[pyo3(pass_module, signature = (prompt="Save as", callback=None, *, folder=None, name=None))]
    fn select_output(
        module: &Bound<'_, PyModule>,
        prompt: &str,
        callback: Option<Bound<'_, PyAny>>,
        folder: Option<std::path::PathBuf>,
        name: Option<&str>,
    ) -> PyResult<Option<String>> {
        let path = processing_glfw::desktop::select_output(prompt, folder.as_deref(), name);
        selected(module, path, callback)
    }

    /// Asks for a folder and returns its path, or `None` if the dialog is cancelled.
    #[pyfunction]
    #[pyo3(pass_module, signature = (prompt="Select a folder", callback=None, *, folder=None))]
    fn select_folder(
        module: &Bound<'_, PyModule>,
        prompt: &str,
        callback: Option<Bound<'_, PyAny>>,
        folder: Option<std::path::PathBuf>,
    ) -> PyResult<Option<String>> {
        let path = processing_glfw::desktop::select_folder(prompt, folder.as_deref());
        selected(module, path, callback)
    }

    /// Opens a web page in the default browser.
    #[pyfunction]
    fn link(url: &str) -> PyResult<()> {
        processing_glfw::desktop::link(url).map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_cursor(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_cursor()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_title(module: &Bound<'_, PyModule>, title: &str) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_title(title)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_move(module: &Bound<'_, PyModule>, x: i32, y: i32) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_move(x, y)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_resize(module: &Bound<'_, PyModule>, w: u32, h: u32) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_resize(w, h)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_resizable(module: &Bound<'_, PyModule>, resizable: bool) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_resizable(resizable)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (monitor=None))]
    fn full_screen(
        module: &Bound<'_, PyModule>,
        monitor: Option<&crate::monitor::Monitor>,
    ) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.full_screen(monitor)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_visible(module: &Bound<'_, PyModule>, visible: bool) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_visible(visible)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_decorated(module: &Bound<'_, PyModule>, decorated: bool) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_decorated(decorated)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_always_on_top(module: &Bound<'_, PyModule>, on_top: bool) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_always_on_top(on_top)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_opacity(module: &Bound<'_, PyModule>, opacity: f32) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_opacity(opacity)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_iconify(module: &Bound<'_, PyModule>) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_iconify()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_restore(module: &Bound<'_, PyModule>) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_restore()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_maximize(module: &Bound<'_, PyModule>) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_maximize()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_center_on(
        module: &Bound<'_, PyModule>,
        monitor: &crate::monitor::Monitor,
    ) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_center_on(monitor)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn window_position_on(
        module: &Bound<'_, PyModule>,
        monitor: &crate::monitor::Monitor,
        x: i32,
        y: i32,
    ) -> PyResult<()> {
        let Some(graphics) = get_graphics(module)? else {
            return Ok(());
        };
        graphics.window_position_on(monitor, x, y)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (width, height, *, transparent=false))]
    fn size(
        module: &Bound<'_, PyModule>,
        width: u32,
        height: u32,
        transparent: bool,
    ) -> PyResult<()> {
        // a re-run setup() keeps its window and resizes it; only transparency needs a new one
        let keep_window = run_called(module)?
            && match get_graphics_mut(module)? {
                Some(mut g) => {
                    let err = |e| PyRuntimeError::new_err(format!("{e}"));
                    let same_kind = processing::prelude::surface_transparent(g.surface.entity)
                        .map_err(err)?
                        == transparent;
                    if same_kind {
                        processing::prelude::surface_resize(g.surface.entity, width, height)
                            .map_err(err)?;
                        g.width = width;
                        g.height = height;
                    }
                    same_kind
                }
                None => false,
            };
        if !keep_window {
            create_graphics_context(module, width, height, transparent)?;
        }

        let py = module.py();
        let sys = PyModule::import(py, "sys")?;
        let frame = sys.getattr("_getframe")?.call1((0,))?;
        let caller_globals = frame.getattr("f_globals")?;
        sync_globals(module, &caller_globals)?;

        Ok(())
    }

    /// Runs the sketch until its window closes.
    #[pyfunction]
    #[pyo3(pass_module, signature = (*, hot_reload=None))]
    fn run(module: &Bound<'_, PyModule>, hot_reload: Option<bool>) -> PyResult<()> {
        let env = detect_environment(module)?;

        if env != "script" {
            warn!("run() was called, but we're in an interactive environment ({env}).");
            return Ok(());
        }

        // a reload can re-execute the sketch's own run() line
        if run_called(module)? {
            return Ok(());
        }
        module.setattr("_run_called", true)?;

        let result: PyResult<()> = Python::attach(|py| {
            let builtins = PyModule::import(py, "builtins")?;
            let locals = &builtins.getattr("locals")?.call0()?;

            let setup_fn = locals.get_item("setup").ok();
            let mut draw_fn = locals.get_item("draw").ok();

            update_loop_state(|s| s.exit_requested = false);
            let exit_requested = || LOOP_STATE.with(|s| s.get().exit_requested);

            // the engine starts before setup() so it can size the sketch to the display
            if get_graphics(module)?.is_none() {
                let asset_path = get_asset_root()?;
                graphics::start_early(&asset_path, Some("warn"))?;
                let sys = PyModule::import(py, "sys")?;
                let frame = sys.getattr("_getframe")?.call1((0,))?;
                surface::sync_display_globals(&frame.getattr("f_globals")?)?;
            }

            if let Some(ref setup) = setup_fn {
                model::setup(module, setup, draw_fn.as_ref())?;
            }
            if exit_requested() {
                return Ok(());
            }

            ensure_graphics(module)?;

            let globals = if let Some(ref draw) = draw_fn {
                draw.getattr("__globals__")?
            } else if let Some(ref setup) = setup_fn {
                setup.getattr("__globals__")?
            } else {
                locals.clone()
            };
            sync_globals(module, &globals)?;

            let hot_module = PyModule::import(py, "processing_py._hot")?;

            // no draw is defined. flush any top level code and then idle
            if draw_fn.is_none() {
                if hot_module
                    .call_method1("enabled", (hot_reload,))?
                    .is_truthy()?
                {
                    warn!("hot reload needs a draw() function; running without it.");
                }
                {
                    let mut graphics = get_graphics_mut(module)?
                        .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
                    graphics.surface.poll_events();
                }

                get_graphics(module)?
                    .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?
                    .end_draw()?;

                loop {
                    py.check_signals()?;
                    {
                        let mut graphics = get_graphics_mut(module)?
                            .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
                        if !graphics.surface.poll_events() {
                            break;
                        }
                    }
                    // callbacks read this poll's input, not the last frame's
                    sync_globals(module, &globals)?;
                    dispatch_event_callbacks(module, locals)?;
                    if exit_requested() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }

                return Ok(());
            }
            let draw_fn_ref = draw_fn.as_mut().expect("checked above");
            let mut first_frame = true;

            let hot = hot_module.call_method1("start", (&globals, hot_reload))?;
            let hot = (!hot.is_none()).then_some(hot);
            // under hot reload, a failed draw() waits for the next edit
            let mut draw_failed = false;

            loop {
                // catches Ctrl-C while paused
                py.check_signals()?;
                if let Some(ref hot) = hot {
                    let setup_changed = hot.call_method0("poll")?;
                    if !setup_changed.is_none() {
                        if setup_changed.is_truthy()?
                            && let Ok(setup) = globals.get_item("setup")
                        {
                            // a changed setup() restarts the sketch in place
                            LOOP_STATE.set(LoopState::default());
                            processing::prelude::set_frame_count(0)
                                .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
                            if let Some(mut graphics) = get_graphics_mut(module)? {
                                graphics.surface.close_added_windows()?;
                            }
                            let draw = globals.get_item("draw").ok();
                            if let Err(e) = model::setup(module, &setup, draw.as_ref()) {
                                report_live_error(py, e)?;
                            }
                        }
                        if let Ok(draw) = globals.get_item("draw") {
                            *draw_fn_ref = draw;
                        }
                        draw_failed = false;
                        first_frame = true;
                    }
                }

                {
                    let mut graphics = get_graphics_mut(module)?
                        .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
                    if !graphics.surface.poll_events() {
                        break;
                    }
                    forget_closed_windows(module, &graphics)?;
                }

                // callbacks read this poll's input, not the last frame's
                sync_globals(module, &globals)?;
                if let Err(e) = dispatch_event_callbacks(module, locals) {
                    if hot.is_none() {
                        return Err(e);
                    }
                    report_live_error(py, e)?;
                }
                if exit_requested() {
                    break;
                }

                let should_draw = !draw_failed
                    && (first_frame
                        || LOOP_STATE.with(|s| {
                            let state = s.get();
                            state.looping || state.redraw_requested
                        }));

                if !should_draw {
                    std::thread::sleep(std::time::Duration::from_millis(16));
                    continue;
                }
                first_frame = false;
                let frame_start = std::time::Instant::now();

                processing::prelude::advance_frame_count()
                    .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;

                // One draw() per frame drives every window. Globals target the
                // primary window; any additional window is drawn via its own
                // Graphics methods, exactly like an offscreen buffer. Each window
                // is begun before draw() and presented after.
                let windows = collect_windows(module)?;
                for wg in &windows {
                    wg.bind(py).borrow().begin_draw()?;
                }
                sync_globals(module, &globals)?;
                let drawn = model::draw(module, draw_fn_ref);
                for wg in &windows {
                    wg.bind(py).borrow().end_draw()?;
                }
                if let Err(e) = drawn {
                    if hot.is_none() {
                        return Err(e);
                    }
                    report_live_error(py, e)?;
                    draw_failed = true;
                }

                update_loop_state(|s| s.redraw_requested = false);
                if exit_requested() {
                    break;
                }
                if let Some(interval) = LOOP_STATE.with(|s| s.get().frame_interval) {
                    std::thread::sleep(interval.saturating_sub(frame_start.elapsed()));
                }
            }

            Ok(())
        })
        .or_else(|e: PyErr| {
            // Ctrl-C quits the sketch like closing its window
            Python::attach(|py| {
                if e.is_instance_of::<pyo3::exceptions::PyKeyboardInterrupt>(py) {
                    Ok(())
                } else {
                    Err(e)
                }
            })
        });

        // the model's objects are released while the app they belong to exists
        model::clear(module)?;

        // tear down the app while the thread-local is still alive; the eager
        // TLS destructor aborts inside a Bevy resource drop
        let _ = ::processing::exit(0);

        result
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn mode_3d(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).mode_3d()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn mode_2d(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).mode_2d()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn camera_position(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).camera_position(args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn camera_look_at(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).camera_look_at(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn orbit_camera(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).orbit_camera()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn free_camera(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).free_camera()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn pan_camera(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).pan_camera()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn disable_camera(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).disable_camera()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn camera_distance(module: &Bound<'_, PyModule>, distance: f32) -> PyResult<()> {
        graphics!(module).camera_distance(distance)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn camera_center(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).camera_center(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn camera_min_distance(module: &Bound<'_, PyModule>, min: f32) -> PyResult<()> {
        graphics!(module).camera_min_distance(min)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn camera_max_distance(module: &Bound<'_, PyModule>, max: f32) -> PyResult<()> {
        graphics!(module).camera_max_distance(max)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn camera_speed(module: &Bound<'_, PyModule>, speed: f32) -> PyResult<()> {
        graphics!(module).camera_speed(speed)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn camera_reset(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).camera_reset()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn push_matrix(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).push_matrix()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn pop_matrix(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).pop_matrix()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn push_style(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).push_style()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn pop_style(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).pop_style()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn push(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).push()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn pop(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).pop()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn translate(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).translate(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn rotate(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).rotate(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn rotate_x(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).rotate_x(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn rotate_y(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).rotate_y(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn rotate_z(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).rotate_z(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (angle, *args))]
    fn rotate_axis(
        module: &Bound<'_, PyModule>,
        angle: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).rotate_axis(angle, args)
    }

    #[pyfunction(name = "box")]
    #[pyo3(pass_module, signature = (*args))]
    fn draw_box(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).draw_box(args)
    }

    /// Loads an OBJ or STL file or URL as a geometry.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn load_model(module: &Bound<'_, PyModule>, path: &str) -> PyResult<Geometry> {
        ensure_graphics(module)?;
        let entity = processing_render::model_load(path)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        Ok(Geometry { entity })
    }

    /// Loads an SVG file or URL; its `geometry()` is the drawing, by element id if one is given.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn load_svg(module: &Bound<'_, PyModule>, path: &str) -> PyResult<super::svg::Svg> {
        ensure_graphics(module)?;
        super::svg::Svg::load(path)
    }

    /// Stores the drawing that follows in a geometry, a new one unless one is given.
    #[pyfunction]
    #[pyo3(pass_module, signature = (geometry=None))]
    fn begin_geometry(
        module: &Bound<'_, PyModule>,
        geometry: Option<&Bound<'_, Geometry>>,
    ) -> PyResult<()> {
        let geometry = geometry.map(|geometry| geometry.clone().unbind());
        graphics!(module).begin_geometry(module.py(), geometry)
    }

    /// Ends the recording and returns the geometry that holds it.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn end_geometry(module: &Bound<'_, PyModule>) -> PyResult<Py<Geometry>> {
        graphics!(module).end_geometry(module.py())
    }

    /// Draws a geometry, at a position if one is given, stretched to a width and height if given.
    #[pyfunction]
    #[pyo3(pass_module, signature = (geometry, x=None, y=None, w=None, h=None))]
    fn draw_geometry(
        module: &Bound<'_, PyModule>,
        geometry: &Bound<'_, Geometry>,
        x: Option<f32>,
        y: Option<f32>,
        w: Option<f32>,
        h: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).draw_geometry(&*geometry.extract::<PyRef<Geometry>>()?, x, y, w, h)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (particles, geometry = None, topology = None))]
    fn particles(
        module: &Bound<'_, PyModule>,
        particles: &Bound<'_, super::particles::Particles>,
        geometry: Option<&Bound<'_, Geometry>>,
        topology: Option<&str>,
    ) -> PyResult<()> {
        let geometry = match geometry {
            Some(g) => Some(g.extract::<PyRef<Geometry>>()?),
            None => None,
        };
        graphics!(module).particles(
            &*particles.extract::<PyRef<super::particles::Particles>>()?,
            geometry.as_deref(),
            topology,
        )
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn red(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::red(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn green(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::green(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn blue(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::blue(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn alpha(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::alpha(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn hue(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::hue(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn saturation(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::saturation(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn brightness(module: &Bound<'_, PyModule>, color: super::color::ColorLike) -> PyResult<f32> {
        let mode = current_color_mode(module)?;
        Ok(super::color::brightness(
            color.into_color(module.py(), &mode)?,
            &mode,
        ))
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn lerp_color(
        module: &Bound<'_, PyModule>,
        from: super::color::ColorLike,
        to: super::color::ColorLike,
        amount: f32,
    ) -> PyResult<super::color::PyColor> {
        let mode = current_color_mode(module)?;
        let py = module.py();
        let (from, to) = (from.into_color(py, &mode)?, to.into_color(py, &mode)?);
        Ok(super::color::lerp_color(from, to, amount, &mode).into())
    }

    #[pyfunction(name = "color")]
    #[pyo3(pass_module, signature = (*args))]
    fn create_color(
        module: &Bound<'_, PyModule>,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<super::color::PyColor> {
        match get_graphics(module)? {
            Some(g) => g.color(args),
            None => {
                let mode = super::color::ColorMode::default();
                super::color::extract_color_with_mode(args, &mode).map(super::color::PyColor::from)
            }
        }
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn background(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).background(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn clear(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).clear()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (mode, max1=None, max2=None, max3=None, max_alpha=None))]
    fn color_mode<'py>(
        module: &Bound<'py, PyModule>,
        mode: &str,
        max1: Option<&Bound<'py, PyAny>>,
        max2: Option<&Bound<'py, PyAny>>,
        max3: Option<&Bound<'py, PyAny>>,
        max_alpha: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<()> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.set_color_mode(mode, max1, max2, max3, max_alpha)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn fill(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).fill(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_fill(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_fill()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn stroke(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).stroke(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_stroke(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_stroke()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn stroke_weight(module: &Bound<'_, PyModule>, weight: f32) -> PyResult<()> {
        graphics!(module).stroke_weight(weight)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn stroke_cap(module: &Bound<'_, PyModule>, cap: &str) -> PyResult<()> {
        graphics!(module).stroke_cap(cap)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn stroke_join(module: &Bound<'_, PyModule>, join: &str) -> PyResult<()> {
        graphics!(module).stroke_join(join)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (mode))]
    fn blend_mode(module: &Bound<'_, PyModule>, mode: &Bound<'_, PyBlendMode>) -> PyResult<()> {
        graphics!(module).blend_mode(&*mode.extract::<PyRef<PyBlendMode>>()?)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn camera(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).camera(args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (fov=None, aspect=None, near=None, far=None))]
    fn perspective(
        module: &Bound<'_, PyModule>,
        fov: Option<f32>,
        aspect: Option<f32>,
        near: Option<f32>,
        far: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).perspective(fov, aspect, near, far)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(pass_module)]
    fn frustum(
        module: &Bound<'_, PyModule>,
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        near: f32,
        far: f32,
    ) -> PyResult<()> {
        graphics!(module).frustum(left, right, bottom, top, near, far)
    }

    #[allow(clippy::too_many_arguments)]
    #[pyfunction]
    #[pyo3(pass_module, signature = (left=None, right=None, bottom=None, top=None, near=None, far=None))]
    fn ortho(
        module: &Bound<'_, PyModule>,
        left: Option<f32>,
        right: Option<f32>,
        bottom: Option<f32>,
        top: Option<f32>,
        near: Option<f32>,
        far: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).ortho(left, right, bottom, top, near, far)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (intensity=processing_render::graphics::DEFAULT_BLOOM_INTENSITY, threshold=0.0))]
    fn bloom(module: &Bound<'_, PyModule>, intensity: f32, threshold: f32) -> PyResult<()> {
        graphics!(module).bloom(intensity, threshold)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_bloom(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_bloom()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (mode=processing::prelude::constants::PBR_NEUTRAL))]
    fn tonemapping(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).tonemapping(mode)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_tonemapping(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_tonemapping()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn rect(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).rect(args)
    }

    /// The GPU and driver the sketch renders with.
    #[pyfunction]
    fn renderer_info() -> PyResult<RendererInfo> {
        ::processing::prelude::renderer_info()
            .map(RendererInfo)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Loads an image from a file and returns an Image object.
    #[pyfunction]
    #[pyo3(pass_module, signature = (image_file, extension=None, *, format=None))]
    fn load_image(
        module: &Bound<'_, PyModule>,
        image_file: &str,
        extension: Option<&str>,
        format: Option<&str>,
    ) -> PyResult<Image> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.load_image(image_file, extension, format)
    }

    /// Starts loading an image and returns it at once; its `width` is 0 until it is ready.
    #[pyfunction]
    #[pyo3(pass_module, signature = (image_file, extension=None, *, format=None))]
    fn request_image(
        module: &Bound<'_, PyModule>,
        image_file: &str,
        extension: Option<&str>,
        format: Option<&str>,
    ) -> PyResult<Image> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.request_image(image_file, extension, format)
    }

    /// Draws an image to the screen.
    ///
    /// Optional `d_width`/`d_height` resize on screen; defaults to the image's
    /// original dimensions. Optional `sx`/`sy`/`s_width`/`s_height` select a
    /// sub-region of the source image in pixels.
    #[pyfunction]
    #[pyo3(pass_module, signature = (source, dx, dy, d_width=None, d_height=None, sx=None, sy=None, s_width=None, s_height=None))]
    #[allow(clippy::too_many_arguments)]
    fn image(
        module: &Bound<'_, PyModule>,
        source: graphics::ImageRef,
        dx: f32,
        dy: f32,
        d_width: Option<f32>,
        d_height: Option<f32>,
        sx: Option<f32>,
        sy: Option<f32>,
        s_width: Option<f32>,
        s_height: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).image(source, dx, dy, d_width, d_height, sx, sy, s_width, s_height)
    }

    /// Sets a tint color applied when drawing images.
    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn tint(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).tint(args)
    }

    /// Removes the current tint so images draw without color modification.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_tint(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_tint()
    }

    /// Changes how image position arguments are interpreted.
    ///
    /// - `CORNER` (default) — `dx`, `dy` is the top-left corner.
    /// - `CENTER` — `dx`, `dy` is the center.
    /// - `CORNERS` — `dx`, `dy` and `d_width`, `d_height` are opposite corners.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn image_mode(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).image_mode(mode)
    }

    /// Creates an empty image. `format` is `RGBA8_SRGB` (default), `RGBA8`, `RGBA16F`, `RGBA32F`,
    /// or a one- or two-channel format: `R8`, `RG8`, `R16F`, `RG16F`, `R32F`, `RG32F`.
    #[pyfunction]
    #[pyo3(pass_module, signature = (width, height, *, format=c::RGBA8_SRGB))]
    fn create_image(
        module: &Bound<'_, PyModule>,
        width: u32,
        height: u32,
        format: &str,
    ) -> PyResult<Image> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.create_image(width, height, format)
    }

    /// Creates an offscreen graphics buffer (Processing `createGraphics`). The
    /// returned `Graphics` renders in the current app — draw into it, use it as a
    /// composite source (`blend`/`copy`), blit it into an image (`copy_from`), or
    /// display it with `image()`. Call `size()` first.
    ///
    /// `format` is `RGBA8_SRGB` (default), `RGBA8`, `RGBA16F`, `RGBA32F`, or a one- or
    /// two-channel format: `R8`, `RG8`, `R16F`, `RG16F`, `R32F`, `RG32F`.
    #[pyfunction]
    #[pyo3(pass_module, signature = (width, height, *, format=c::RGBA8_SRGB))]
    fn create_graphics(
        module: &Bound<'_, PyModule>,
        width: u32,
        height: u32,
        format: &str,
    ) -> PyResult<Graphics> {
        get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        Graphics::wrap_offscreen(width, height, graphics::texture_format(format)?)
    }

    /// Opens an additional window (libprocessing extension; not in Processing).
    /// Returns a window-backed `Graphics` — draw to it with its own methods
    /// inside your normal `draw()`, exactly like an offscreen `create_graphics`
    /// buffer (globals target the primary window). The run loop presents every
    /// window each frame. Call `size()` first.
    #[pyfunction]
    #[pyo3(pass_module, signature = (width, height, title="Processing", *, transparent=false))]
    fn create_window(
        module: &Bound<'_, PyModule>,
        width: u32,
        height: u32,
        title: &str,
        transparent: bool,
    ) -> PyResult<Py<Graphics>> {
        // The main surface owns the shared GLFW instance; add a window to it.
        let surface_entity = {
            let mut main = get_graphics_mut(module)?
                .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
            main.surface.add_window(width, height, transparent, title)?
        };
        // The GLFW window is created with the title, but the Window component
        // (which the per-frame sync applies) defaults otherwise — set it too.
        ::processing::prelude::surface_set_title(surface_entity, title.to_string())
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let window = Py::new(
            module.py(),
            Graphics::wrap_window(surface_entity, width, height)?,
        )?;
        register_window(module, &window)?;
        Ok(window)
    }

    /// Creates a GPU particle system (Processing `createParticles`) from a count or a `Geometry`.
    /// Attributes are created on first use.
    #[pyfunction]
    #[pyo3(signature = (source, attributes=None))]
    fn create_particles(
        source: &Bound<'_, PyAny>,
        attributes: Option<Vec<PyRef<'_, super::particles::Attribute>>>,
    ) -> PyResult<super::particles::Particles> {
        super::particles::Particles::create(source, attributes)
    }

    /// Runs a compute over `x` by `y` by `z` invocations, after setting any keywords as its
    /// values. The count is rounded up to whole workgroups.
    #[pyfunction]
    #[pyo3(signature = (compute, x, y=1, z=1, **kwargs))]
    fn compute(
        compute: &Compute,
        x: u32,
        y: u32,
        z: u32,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        compute.set(kwargs)?;
        ::processing::prelude::compute_run(compute.entity, x, y, z)
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))
    }

    /// Creates a compute pass from a shader (Processing-style `createCompute`).
    #[pyfunction]
    fn create_compute(shader: &Shader) -> PyResult<Compute> {
        Compute::create(shader)
    }

    /// Creates a GPU storage buffer: `count` elements of a type (`create_buffer(Vec3, 100)`),
    /// initial `data`, or `size` raw bytes.
    #[pyfunction]
    #[pyo3(signature = (element=None, count=None, *, size=None, data=None))]
    fn create_buffer(
        element: Option<&Bound<'_, PyAny>>,
        count: Option<u64>,
        size: Option<u64>,
        data: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Buffer> {
        match (element, count) {
            (Some(element), Some(count)) if size.is_none() && data.is_none() => {
                Buffer::create_of(element, count)
            }
            (None, None) => Buffer::create(size, data),
            _ => Err(pyo3::exceptions::PyTypeError::new_err(
                "create_buffer takes an element type and a count, or size=, or data=",
            )),
        }
    }

    /// Creates a mesh builder (Processing `createShape`-style).
    #[pyfunction]
    #[pyo3(signature = (**kwargs))]
    fn create_geometry(kwargs: Option<&Bound<'_, PyDict>>) -> PyResult<Geometry> {
        Geometry::create(kwargs)
    }

    /// Creates a shader from WGSL/WESL source.
    #[pyfunction]
    fn create_shader(source: &str) -> PyResult<Shader> {
        Shader::from_source(source)
    }

    /// Loads a shader from a file (Processing `loadShader`).
    #[pyfunction]
    fn load_shader(path: &str) -> PyResult<Shader> {
        Shader::from_path(path)
    }

    /// Adds a light to this frame.
    #[pyfunction]
    #[pyo3(pass_module, signature = (light))]
    fn light(module: &Bound<'_, PyModule>, light: &Bound<'_, Light>) -> PyResult<()> {
        graphics!(module).light(&*light.extract::<PyRef<Light>>()?)
    }

    /// Adds a directional light to this frame; a strength of 1 lights a white surface facing it to white.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, position=None, look_at=None))]
    fn directional_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
    ) -> PyResult<()> {
        graphics!(module).directional_light(color, strength, position, look_at)
    }

    /// Adds a point light to this frame; with a `reach` it dims with distance and has its strength at that distance.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn point_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<()> {
        graphics!(module).point_light(
            color, strength, position, look_at, reach, falloff, range, radius,
        )
    }

    /// Adds a spot light to this frame; `angle` is from its axis to the edge of the cone.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, angle=std::f32::consts::FRAC_PI_4, softness=0.15, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn spot_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        angle: f32,
        softness: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<()> {
        graphics!(module).spot_light(
            color, strength, angle, softness, position, look_at, reach, falloff, range, radius,
        )
    }

    /// Adds light from every direction to this frame; a strength of 1 shows surfaces in their own color.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0))]
    fn ambient_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
    ) -> PyResult<()> {
        graphics!(module).ambient_light(color, strength)
    }

    /// Adds the default lighting to this frame: a gray ambient light and a light along the -z axis.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn lights(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).lights()
    }

    /// Creates a directional light; a strength of 1 lights a white surface facing it to white.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, position=None, look_at=None))]
    fn create_directional_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
    ) -> PyResult<Light> {
        get_graphics(module)?
            .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?
            .create_directional_light(color, strength, position, look_at)
    }

    /// Creates a point light; with a `reach` it dims with distance and has its strength at that distance.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn create_point_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<Light> {
        get_graphics(module)?
            .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?
            .create_point_light(
                color, strength, position, look_at, reach, falloff, range, radius,
            )
    }

    /// Creates a spot light; `angle` is from its axis to the edge of the cone.
    #[pyfunction]
    #[pyo3(pass_module, signature = (color, strength=1.0, *, angle=std::f32::consts::FRAC_PI_4, softness=0.15, position=None, look_at=None, reach=None, falloff=2.0, range=None, radius=0.0))]
    #[allow(clippy::too_many_arguments)]
    fn create_spot_light(
        module: &Bound<'_, PyModule>,
        color: &Bound<'_, PyAny>,
        strength: f32,
        angle: f32,
        softness: f32,
        position: Option<super::math::Vec3Like>,
        look_at: Option<super::math::Vec3Like>,
        reach: Option<f32>,
        falloff: f32,
        range: Option<f32>,
        radius: f32,
    ) -> PyResult<Light> {
        get_graphics(module)?
            .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?
            .create_spot_light(
                color, strength, angle, softness, position, look_at, reach, falloff, range, radius,
            )
    }

    #[pyfunction(name = "sphere")]
    #[pyo3(pass_module, signature = (radius, sectors=32, stacks=18))]
    fn draw_sphere(
        module: &Bound<'_, PyModule>,
        radius: f32,
        sectors: u32,
        stacks: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_sphere(radius, sectors, stacks)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (material))]
    fn material(module: &Bound<'_, PyModule>, material: &Bound<'_, Material>) -> PyResult<()> {
        graphics!(module).material(&*material.extract::<PyRef<Material>>()?)
    }

    /// Creates a new material, mirroring Processing's `createMaterial()`.
    ///
    /// With no arguments a PBR material is created; pass a `Shader` for a custom
    /// material. Any additional keyword arguments (albedo, roughness, metallic,
    /// emissive, unlit, ...) are applied immediately.
    #[pyfunction]
    #[pyo3(signature = (shader=None, **kwargs))]
    fn create_material(
        shader: Option<&Shader>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Material> {
        Material::new(shader, kwargs)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (kind, *args, **kwargs))]
    fn filter(
        module: &Bound<'_, PyModule>,
        kind: Bound<'_, PyAny>,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        graphics!(module).filter(kind, args, kwargs)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (src, mode, *, src_rect=None, dst_rect=None, opacity=1.0))]
    fn blend(
        module: &Bound<'_, PyModule>,
        src: &Bound<'_, PyAny>,
        mode: &graphics::PyBlendMode,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
        opacity: f32,
    ) -> PyResult<()> {
        graphics!(module).blend(src, mode, src_rect, dst_rect, opacity)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args, src_rect=None, dst_rect=None))]
    fn copy(
        module: &Bound<'_, PyModule>,
        args: &Bound<'_, PyTuple>,
        src_rect: Option<[f32; 4]>,
        dst_rect: Option<[f32; 4]>,
    ) -> PyResult<()> {
        graphics!(module).copy(args, src_rect, dst_rect)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn mask(module: &Bound<'_, PyModule>, mask: &Bound<'_, PyAny>) -> PyResult<()> {
        graphics!(module).mask(mask)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*, decay=0.95, zoom=1.0, angle=0.0, offset=(0.0, 0.0)))]
    fn feedback(
        module: &Bound<'_, PyModule>,
        decay: f32,
        zoom: f32,
        angle: f32,
        offset: (f32, f32),
    ) -> PyResult<()> {
        graphics!(module).feedback(decay, zoom, angle, offset)
    }

    // --- Text ---

    #[pyfunction]
    #[pyo3(pass_module, signature = (content, x, y, *args, max_w=None, max_h=None, stroke_weight=None))]
    #[allow(clippy::too_many_arguments)]
    fn text(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
        max_w: Option<f32>,
        max_h: Option<f32>,
        stroke_weight: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).text(content, x, y, args, max_w, max_h, stroke_weight)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (size=None))]
    fn text_size(module: &Bound<'_, PyModule>, size: Option<f32>) -> PyResult<Option<f32>> {
        graphics!(module).text_size(size)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (h, v=None))]
    fn text_align(module: &Bound<'_, PyModule>, h: &str, v: Option<&str>) -> PyResult<()> {
        graphics!(module).text_align(h, v)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_leading(module: &Bound<'_, PyModule>, leading: f32) -> PyResult<()> {
        graphics!(module).text_leading(leading)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (font=None, size=None))]
    fn text_font(
        module: &Bound<'_, PyModule>,
        font: Option<&Bound<'_, PyAny>>,
        size: Option<f32>,
    ) -> PyResult<()> {
        graphics!(module).text_font(font, size)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_style(module: &Bound<'_, PyModule>, style: &str) -> PyResult<()> {
        graphics!(module).text_style(style)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_wrap(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).text_wrap(mode)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_width(module: &Bound<'_, PyModule>, content: &str) -> PyResult<f32> {
        graphics!(module).text_width(content)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_ascent(module: &Bound<'_, PyModule>) -> PyResult<f32> {
        graphics!(module).text_ascent()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_descent(module: &Bound<'_, PyModule>) -> PyResult<f32> {
        graphics!(module).text_descent()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (content, x, y, max_w=None, max_h=None))]
    fn text_bounds(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
        max_w: Option<f32>,
        max_h: Option<f32>,
    ) -> PyResult<(f32, f32, f32, f32)> {
        graphics!(module).text_bounds(content, x, y, max_w, max_h)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_line_count(module: &Bound<'_, PyModule>, content: &str) -> PyResult<usize> {
        graphics!(module).text_line_count(content)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_weight(module: &Bound<'_, PyModule>, weight: f32) -> PyResult<()> {
        graphics!(module).text_weight(weight)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_variation(module: &Bound<'_, PyModule>, tag: &str, value: f32) -> PyResult<()> {
        graphics!(module).text_variation(tag, value)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn clear_text_variations(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).clear_text_variations()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (tag, value=None))]
    fn text_feature(
        module: &Bound<'_, PyModule>,
        tag: &str,
        value: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        graphics!(module).text_feature(tag, value)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_text_feature(module: &Bound<'_, PyModule>, tag: &str) -> PyResult<()> {
        graphics!(module).no_text_feature(tag)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn clear_text_features(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).clear_text_features()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_glyph_colors(
        module: &Bound<'_, PyModule>,
        colors: Vec<PyRef<'_, PyColor>>,
    ) -> PyResult<()> {
        graphics!(module).text_glyph_colors(colors)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (path, size=None))]
    fn load_font(module: &Bound<'_, PyModule>, path: &str, size: Option<f32>) -> PyResult<Font> {
        graphics!(module).load_font(path, size)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (name, size=None))]
    fn create_font(module: &Bound<'_, PyModule>, name: &str, size: Option<f32>) -> PyResult<Font> {
        graphics!(module).create_font(name, size)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn list_fonts(module: &Bound<'_, PyModule>) -> PyResult<Vec<String>> {
        graphics!(module).list_fonts()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_to_paths(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
    ) -> PyResult<Vec<Vec<Py<PyAny>>>> {
        graphics!(module).text_to_paths(content, x, y)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_to_contours(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
    ) -> PyResult<Vec<Vec<Py<PyAny>>>> {
        graphics!(module).text_to_contours(content, x, y)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (content, x, y, sample_factor=None))]
    fn text_to_points(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
        sample_factor: Option<f32>,
    ) -> PyResult<Vec<[f32; 2]>> {
        graphics!(module).text_to_points(content, x, y, sample_factor)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn text_to_model(
        module: &Bound<'_, PyModule>,
        content: &str,
        x: f32,
        y: f32,
        depth: f32,
    ) -> PyResult<Geometry> {
        graphics!(module).text_to_model(content, x, y, depth)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn roughness(module: &Bound<'_, PyModule>, value: f32) -> PyResult<()> {
        graphics!(module).roughness(value)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn metallic(module: &Bound<'_, PyModule>, value: f32) -> PyResult<()> {
        graphics!(module).metallic(value)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn emissive(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).emissive(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn texture(module: &Bound<'_, PyModule>, source: graphics::ImageRef) -> PyResult<()> {
        graphics!(module).texture(source)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_texture(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_texture()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn texture_transform(
        module: &Bound<'_, PyModule>,
        transform: crate::math::PyAffine2,
    ) -> PyResult<()> {
        graphics!(module).texture_transform(transform)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn unlit(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).unlit()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn no_lights(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).no_lights()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn ellipse(module: &Bound<'_, PyModule>, cx: f32, cy: f32, w: f32, h: f32) -> PyResult<()> {
        graphics!(module).ellipse(cx, cy, w, h)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn circle(module: &Bound<'_, PyModule>, cx: f32, cy: f32, d: f32) -> PyResult<()> {
        graphics!(module).circle(cx, cy, d)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x1, y1, x2, y2, *args))]
    fn line(
        module: &Bound<'_, PyModule>,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).line(x1, y1, x2, y2, args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn triangle(
        module: &Bound<'_, PyModule>,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
    ) -> PyResult<()> {
        graphics!(module).triangle(x1, y1, x2, y2, x3, y3)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn quad(
        module: &Bound<'_, PyModule>,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics!(module).quad(x1, y1, x2, y2, x3, y3, x4, y4)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn point(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<()> {
        graphics!(module).point(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, s))]
    fn square(module: &Bound<'_, PyModule>, x: f32, y: f32, s: f32) -> PyResult<()> {
        graphics!(module).square(x, y, s)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (cx, cy, w, h, start, stop, mode=None))]
    fn arc(
        module: &Bound<'_, PyModule>,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        start: f32,
        stop: f32,
        mode: Option<&str>,
    ) -> PyResult<()> {
        graphics!(module).arc(cx, cy, w, h, start, stop, mode)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn bezier(
        module: &Bound<'_, PyModule>,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics!(module).bezier(x1, y1, x2, y2, x3, y3, x4, y4)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn curve(
        module: &Bound<'_, PyModule>,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        x3: f32,
        y3: f32,
        x4: f32,
        y4: f32,
    ) -> PyResult<()> {
        graphics!(module).curve(x1, y1, x2, y2, x3, y3, x4, y4)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (kind=processing::prelude::constants::POLYGON))]
    fn begin_shape(module: &Bound<'_, PyModule>, kind: &str) -> PyResult<()> {
        graphics!(module).begin_shape(kind)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (close=false))]
    fn end_shape(module: &Bound<'_, PyModule>, close: bool) -> PyResult<()> {
        graphics!(module).end_shape(close)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, *args))]
    fn vertex(
        module: &Bound<'_, PyModule>,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).vertex(x, y, args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn normal(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).normal(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn hint(module: &Bound<'_, PyModule>, which: &str) -> PyResult<()> {
        graphics!(module).hint(which)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (value=true, /))]
    fn depth_test(module: &Bound<'_, PyModule>, value: bool) -> PyResult<()> {
        graphics!(module).depth_test(value)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (value=true, /))]
    fn depth_sort(module: &Bound<'_, PyModule>, value: bool) -> PyResult<()> {
        graphics!(module).depth_sort(value)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (value=true, /))]
    fn depth_write(module: &Bound<'_, PyModule>, value: bool) -> PyResult<()> {
        graphics!(module).depth_write(value)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn curve_tightness(module: &Bound<'_, PyModule>, tightness: f32) -> PyResult<()> {
        graphics!(module).curve_tightness(tightness)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn texture_mode(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).texture_mode(mode)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (cx1, cy1, cx2, cy2, x, y, *args))]
    #[allow(clippy::too_many_arguments)]
    fn bezier_vertex(
        module: &Bound<'_, PyModule>,
        cx1: f32,
        cy1: f32,
        cx2: f32,
        cy2: f32,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).bezier_vertex(cx1, cy1, cx2, cy2, x, y, args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (cx, cy, x, y, *args))]
    fn quadratic_vertex(
        module: &Bound<'_, PyModule>,
        cx: f32,
        cy: f32,
        x: f32,
        y: f32,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).quadratic_vertex(cx, cy, x, y, args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn curve_vertex(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<()> {
        graphics!(module).curve_vertex(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn begin_contour(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).begin_contour()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn end_contour(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).end_contour()
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn reset_matrix(module: &Bound<'_, PyModule>) -> PyResult<()> {
        graphics!(module).reset_matrix()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn apply_matrix(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).apply_matrix(args)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn set_matrix(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).set_matrix(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn get_matrix(module: &Bound<'_, PyModule>) -> PyResult<[f32; 16]> {
        graphics!(module).get_matrix()
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn screen_x(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).screen_x(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn screen_y(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).screen_y(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn screen_z(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).screen_z(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn model_x(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).model_x(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn model_y(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).model_y(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, z=0.0))]
    fn model_z(module: &Bound<'_, PyModule>, x: f32, y: f32, z: f32) -> PyResult<f32> {
        graphics!(module).model_z(x, y, z)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (sx, sy, depth=0.0))]
    fn world_x(module: &Bound<'_, PyModule>, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics!(module).world_x(sx, sy, depth)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (sx, sy, depth=0.0))]
    fn world_y(module: &Bound<'_, PyModule>, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics!(module).world_y(sx, sy, depth)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (sx, sy, depth=0.0))]
    fn world_z(module: &Bound<'_, PyModule>, sx: f32, sy: f32, depth: f32) -> PyResult<f32> {
        graphics!(module).world_z(sx, sy, depth)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, w=None, h=None))]
    fn get(
        module: &Bound<'_, PyModule>,
        x: i64,
        y: i64,
        w: Option<u32>,
        h: Option<u32>,
    ) -> PyResult<Py<PyAny>> {
        graphics!(module).get(module.py(), x, y, w, h)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (x, y, *args))]
    fn set(
        module: &Bound<'_, PyModule>,
        x: i64,
        y: i64,
        args: &Bound<'_, PyTuple>,
    ) -> PyResult<()> {
        graphics!(module).set(x, y, args)
    }

    /// The numbers the canvas stores at a pixel, as `(r, g, b, a)`.
    #[pyfunction]
    #[pyo3(pass_module)]
    fn get_values(module: &Bound<'_, PyModule>, x: i64, y: i64) -> PyResult<(f32, f32, f32, f32)> {
        graphics!(module).get_values(x, y)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn load_pixels(module: &Bound<'_, PyModule>, py: Python<'_>) -> PyResult<Py<PyList>> {
        graphics!(module).load_pixels(py)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (pixels=None))]
    fn update_pixels(
        module: &Bound<'_, PyModule>,
        py: Python<'_>,
        pixels: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<()> {
        graphics!(module).update_pixels(py, pixels)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn save(module: &Bound<'_, PyModule>, filename: &str) -> PyResult<()> {
        graphics!(module).save(filename)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (filename=None))]
    fn save_frame(module: &Bound<'_, PyModule>, filename: Option<&str>) -> PyResult<()> {
        let count = ::processing::prelude::frame_count()
            .map_err(|e| PyRuntimeError::new_err(format!("{e}")))?;
        let name = match filename {
            Some(f) => substitute_frame_number(f, count),
            None => format!("screen-{count:04}.png"),
        };
        graphics!(module).save(&name)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (*args))]
    fn scale(module: &Bound<'_, PyModule>, args: &Bound<'_, PyTuple>) -> PyResult<()> {
        graphics!(module).scale(args)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn shear_x(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).shear_x(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn shear_y(module: &Bound<'_, PyModule>, angle: f32) -> PyResult<()> {
        graphics!(module).shear_y(angle)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn rect_mode(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).rect_mode(mode)
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn ellipse_mode(module: &Bound<'_, PyModule>, mode: &str) -> PyResult<()> {
        graphics!(module).ellipse_mode(mode)
    }

    #[pyfunction(name = "cylinder")]
    #[pyo3(pass_module, signature = (radius, height, detail=24))]
    fn draw_cylinder(
        module: &Bound<'_, PyModule>,
        radius: f32,
        height: f32,
        detail: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_cylinder(radius, height, detail)
    }

    #[pyfunction(name = "cone")]
    #[pyo3(pass_module, signature = (radius, height, detail=24))]
    fn draw_cone(
        module: &Bound<'_, PyModule>,
        radius: f32,
        height: f32,
        detail: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_cone(radius, height, detail)
    }

    #[pyfunction(name = "torus")]
    #[pyo3(pass_module, signature = (radius, tube_radius, major_segments=24, minor_segments=16))]
    fn draw_torus(
        module: &Bound<'_, PyModule>,
        radius: f32,
        tube_radius: f32,
        major_segments: u32,
        minor_segments: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_torus(radius, tube_radius, major_segments, minor_segments)
    }

    #[pyfunction(name = "plane")]
    #[pyo3(pass_module)]
    fn draw_plane(module: &Bound<'_, PyModule>, width: f32, height: f32) -> PyResult<()> {
        graphics!(module).draw_plane(width, height)
    }

    #[pyfunction(name = "capsule")]
    #[pyo3(pass_module, signature = (radius, length, detail=24))]
    fn draw_capsule(
        module: &Bound<'_, PyModule>,
        radius: f32,
        length: f32,
        detail: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_capsule(radius, length, detail)
    }

    #[pyfunction(name = "conical_frustum")]
    #[pyo3(pass_module, signature = (radius_top, radius_bottom, height, detail=24))]
    fn draw_conical_frustum(
        module: &Bound<'_, PyModule>,
        radius_top: f32,
        radius_bottom: f32,
        height: f32,
        detail: u32,
    ) -> PyResult<()> {
        graphics!(module).draw_conical_frustum(radius_top, radius_bottom, height, detail)
    }

    #[pyfunction(name = "tetrahedron")]
    #[pyo3(pass_module)]
    fn draw_tetrahedron(module: &Bound<'_, PyModule>, radius: f32) -> PyResult<()> {
        graphics!(module).draw_tetrahedron(radius)
    }

    #[cfg(feature = "video")]
    #[pyfunction]
    fn create_video(path: &str) -> PyResult<video::Video> {
        video::Video::new(path)
    }

    /// Opens a video file that frames are added to with `add_frame()`.
    #[cfg(feature = "video")]
    #[pyfunction]
    #[pyo3(signature = (path, *, fps=None, codec=video::H264, hardware=None, crf=None, bitrate=None, realtime=false))]
    fn create_recorder(
        path: &str,
        fps: Option<f64>,
        codec: u8,
        hardware: Option<bool>,
        crf: Option<u8>,
        bitrate: Option<u64>,
        realtime: bool,
    ) -> PyResult<video::Recorder> {
        let settings = video::record_settings(fps, codec, hardware, crf, bitrate, realtime)?;
        video::Recorder::create(path, settings)
    }

    /// Records the canvas to a video file, one frame per `draw()`, with sketch time stepped to match.
    #[cfg(feature = "video")]
    #[pyfunction]
    #[pyo3(pass_module, signature = (path, *, fps=None, codec=video::H264, hardware=None, crf=None, bitrate=None, realtime=false))]
    #[allow(clippy::too_many_arguments)]
    fn begin_record(
        module: &Bound<'_, PyModule>,
        path: &str,
        fps: Option<f64>,
        codec: u8,
        hardware: Option<bool>,
        crf: Option<u8>,
        bitrate: Option<u64>,
        realtime: bool,
    ) -> PyResult<()> {
        graphics!(module).begin_record(path, fps, codec, hardware, crf, bitrate, realtime)
    }

    /// Finishes the recording and returns the number of frames in the file.
    #[cfg(feature = "video")]
    #[pyfunction]
    #[pyo3(pass_module)]
    fn end_record(module: &Bound<'_, PyModule>) -> PyResult<u64> {
        graphics!(module).end_record()
    }

    #[cfg(feature = "webcam")]
    #[pyfunction]
    #[pyo3(signature = (width=None, height=None, framerate=None))]
    fn create_webcam(
        width: Option<u32>,
        height: Option<u32>,
        framerate: Option<u32>,
    ) -> PyResult<webcam::Webcam> {
        webcam::Webcam::new(width, height, framerate)
    }

    #[pyfunction]
    fn midi_connect(port: usize) -> PyResult<()> {
        midi::connect(port)
    }
    #[pyfunction]
    fn midi_disconnect() -> PyResult<()> {
        midi::disconnect()
    }
    #[pyfunction]
    fn midi_refresh_ports() -> PyResult<()> {
        midi::refresh_ports()
    }
    #[pyfunction]
    fn midi_list_ports() -> PyResult<Vec<String>> {
        midi::list_ports()
    }
    #[pyfunction]
    fn midi_play_notes(note: u8, duration: u64) -> PyResult<()> {
        midi::play_notes(note, duration)
    }
    #[pyfunction]
    fn midi_note_on(note: u8, velocity: u8) -> PyResult<()> {
        midi::note_on(note, velocity)
    }
    #[pyfunction]
    fn midi_note_off(note: u8) -> PyResult<()> {
        midi::note_off(note)
    }
    #[pyfunction]
    fn midi_list_input_ports() -> PyResult<Vec<String>> {
        midi::list_input_ports()
    }
    /// Connect to a MIDI input and return its name. `port` is a number from
    /// `midi_list_input_ports()` or part of a port name like `"IAC"`; the
    /// default is the first port.
    #[pyfunction]
    #[pyo3(signature = (port=None))]
    fn midi_connect_input(port: Option<&Bound<'_, PyAny>>) -> PyResult<String> {
        midi::connect_input(port)
    }
    #[pyfunction]
    fn midi_disconnect_input() -> PyResult<()> {
        midi::disconnect_input()
    }
    /// Every MIDI message received since the last call, oldest first.
    #[pyfunction]
    fn midi_read() -> PyResult<Vec<midi::PyMidiMessage>> {
        midi::read()
    }

    #[pyfunction]
    fn key_is_down(key_code: u32) -> PyResult<bool> {
        input::key_is_down(key_code)
    }

    #[pyfunction]
    fn key_just_pressed(key_code: u32) -> PyResult<bool> {
        input::key_just_pressed(key_code)
    }

    #[pyfunction]
    #[pyo3(pass_module, signature = (density=None))]
    fn pixel_density<'py>(
        module: &Bound<'py, PyModule>,
        density: Option<f32>,
    ) -> PyResult<Py<PyAny>> {
        let py = module.py();
        match density {
            Some(d) => {
                graphics!(module).surface.set_pixel_density(d)?;
                Ok(py.None())
            }
            None => {
                let graphics = get_graphics(module)?
                    .ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
                let current = graphics.surface.pixel_density()?;
                Ok(current.into_pyobject(py)?.into_any().unbind())
            }
        }
    }

    #[pyfunction]
    #[pyo3(pass_module)]
    fn display_density(module: &Bound<'_, PyModule>) -> PyResult<f32> {
        let graphics =
            get_graphics(module)?.ok_or_else(|| PyRuntimeError::new_err("call size() first"))?;
        graphics.surface.display_density()
    }

    // private stuff

    #[pyfunction]
    fn _dyn_frame_count() -> PyResult<u32> {
        time::frame_count()
    }

    #[pyfunction]
    fn _dyn_delta_time() -> PyResult<f32> {
        time::delta_time()
    }

    #[pyfunction]
    fn _dyn_elapsed_time() -> PyResult<f32> {
        time::elapsed_time()
    }

    #[pyfunction]
    fn monitors() -> PyResult<Vec<monitor::Monitor>> {
        monitor::list()
    }

    #[pyfunction]
    fn primary_monitor() -> PyResult<Option<monitor::Monitor>> {
        monitor::primary()
    }
}
