from .processing_py import *

# `from .processing_py import *` above binds Processing globals that shadow Python
# builtins (e.g. `set`, `filter`, `get`), so this module reaches builtins it needs
# through an explicit alias rather than the shadowed names.
import builtins as _builtins

# re-export native submodules that have no Python counterpart as submodules of
# this module, so users can import from `processing_py.color` without knowing about
# the internal structure of the native module.
import sys as _sys
from . import processing_py as _native

_sys.modules[f"{__name__}._dmx"] = _native._dmx
_sys.modules[f"{__name__}._osc"] = _native._osc
_sys.modules[f"{__name__}._serial"] = _native._serial

_color = getattr(_native, "color", None)
if _color is not None:
    _sys.modules[f"{__name__}.color"] = _color

import importlib as _importlib
math = _importlib.import_module(f"{__name__}.math")  # noqa: E402
from .math import *  # noqa: E402,F401,F403
from ._lazy import lazy  # noqa: E402,F401
from ._shaders import shader_workspace  # noqa: E402,F401

# global var handling. for wildcard import of our module, we copy into globals, otherwise
# we dispatch to get attr and call the underlying getter method

_DYNAMIC_GRAPHICS_ATTRS = (
    "width",
    "height",
    "focused",
    "pixel_width",
    "pixel_height",
    "mouse_x",
    "mouse_y",
    "pmouse_x",
    "pmouse_y",
    "mouse_is_pressed",
    "mouse_inside",
    "mouse_button",
    "moved_x",
    "moved_y",
    "key",
    "key_code",
    "key_is_pressed",
    "window_x",
    "window_y",
)

_DYNAMIC_TIME_ATTRS = (
    "frame_count",
    "delta_time",
    "elapsed_time",
)

_DYNAMIC_DISPLAY_ATTRS = (
    "display_width",
    "display_height",
)

_DEFAULT_GRAPHICS_VALUES = {
    "width": 100,
    "height": 100,
    "focused": False,
    "pixel_width": 100,
    "pixel_height": 100,
    "mouse_x": 0.0,
    "mouse_y": 0.0,
    "pmouse_x": 0.0,
    "pmouse_y": 0.0,
    "mouse_is_pressed": False,
    "mouse_inside": False,
    "mouse_button": None,
    "moved_x": 0.0,
    "moved_y": 0.0,
    "key": None,
    "key_code": None,
    "key_is_pressed": False,
    "window_x": 0,
    "window_y": 0,
}

_DYNAMIC = _DYNAMIC_GRAPHICS_ATTRS + _DYNAMIC_TIME_ATTRS + _DYNAMIC_DISPLAY_ATTRS


def _get_graphics():
    return getattr(_native, "_graphics", None)


def __getattr__(name):
    if name in _DYNAMIC_GRAPHICS_ATTRS:
        g = _get_graphics()
        if g is not None:
            return getattr(g, name)
        return _DEFAULT_GRAPHICS_VALUES[name]
    if name in _DYNAMIC_TIME_ATTRS:
        fn = getattr(_native, f"_dyn_{name}", None)
        if not callable(fn):
            return 0
        try:
            return fn()
        except RuntimeError:
            return 0 if name == "frame_count" else 0.0
    if name in _DYNAMIC_DISPLAY_ATTRS:
        try:
            mon = getattr(_native, "primary_monitor", lambda: None)()
        except RuntimeError:
            return 0
        if mon is None:
            return 0
        return mon.width if name == "display_width" else mon.height
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")


def __dir__():
    return sorted(_builtins.set(list(globals().keys()) + list(_DYNAMIC)))

__all__ = sorted(
    {n for n in dir(_native) if not n.startswith("_")}
    | {n for n in dir(math) if not n.startswith("_")}
    | _builtins.set(_DYNAMIC)
    | {"lazy"}
)

del _sys, _importlib
