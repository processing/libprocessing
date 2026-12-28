import dis
import enum
import functools
import inspect
import random
import sys
import types
import warnings

from . import processing_py as _native

_PLAIN = (int, float, complex, bool, str, bytes, type(None))
_CLOCKS = {"time", "datetime"}
_LIVE_FUNCTIONS = {"millis", "key_is_down", "key_just_pressed", "midi_read", "frame_rate"}
_LIVE_TYPES = {"Webcam", "Video"}
_CONSTANT_TYPES = {"BlendMode", "AttributeFormat"}
_MISSING = object()


_NATIVE_TYPES = {
    value
    for module in (_native, _native.math)
    for value in vars(module).values()
    if isinstance(value, type)
}


class _AlwaysRuns(Exception):
    """The inputs can't be compared; `reason` is None when that is expected."""

    def __init__(self, reason=None):
        self.reason = reason


def _is_library(module_name, filename):
    if module_name.split(".")[0] == "processing_py":
        return True
    return filename.startswith(("<frozen", sys.prefix, sys.base_prefix))


@functools.lru_cache(maxsize=None)
def _names_read(code):
    """The global and closure names `code` loads, each with the attributes read from it."""
    names = []
    chain = None
    for instruction in dis.get_instructions(code):
        op = instruction.opname
        if op in ("LOAD_GLOBAL", "LOAD_NAME", "LOAD_DEREF", "LOAD_CLASSDEREF"):
            chain = [instruction.argval]
            names.append((op.endswith("DEREF"), chain))
        elif op in ("LOAD_ATTR", "LOAD_METHOD") and chain is not None:
            chain.append(instruction.argval)
        else:
            chain = None
    return tuple(dict.fromkeys((closure, tuple(chain)) for closure, chain in names))


def _nested(code):
    yield code
    for const in code.co_consts:
        if isinstance(const, types.CodeType):
            yield from _nested(const)


def _snapshot_function(fn, seen):
    code = fn.__code__
    if fn in seen or _is_library(fn.__module__ or "", code.co_filename):
        return ()
    seen.add(fn)
    cells = dict(zip(code.co_freevars, fn.__closure__ or ()))
    reads = []
    for part in _nested(code):
        for closure, chain in _names_read(part):
            name = chain[0]
            if closure:
                if name not in cells:
                    continue
                try:
                    value = cells[name].cell_contents
                except ValueError:
                    continue
            else:
                value = fn.__globals__.get(name, _MISSING)
                if value is _MISSING:
                    continue
            reads.append((chain, _snapshot_read(value, chain, seen)))
    defaults = _snapshot((fn.__defaults__, fn.__kwdefaults__), "a default argument", seen)
    return (code, defaults, tuple(reads))


def _snapshot_read(value, chain, seen):
    """Snapshots the last attribute of `chain` that can be read without running code."""
    name = chain[0]
    for attribute in chain[1:]:
        if isinstance(value, types.ModuleType):
            if value.__name__ in _CLOCKS:
                raise _AlwaysRuns()
            value = getattr(value, attribute, None)
        elif attribute in getattr(value, "__dict__", ()) and not isinstance(value, type):
            value = value.__dict__[attribute]
        else:
            break
        name = f"{name}.{attribute}"
    return _snapshot(value, f"`{name}`", seen)


def _snapshot(value, name, seen):
    """A hashable copy of `value` that differs once its contents do."""
    kind = type(value)
    if kind in _PLAIN:
        return (kind, value)
    if isinstance(value, enum.Enum):
        return (kind, value.name)
    if kind in (tuple, list):
        return (kind, tuple(_snapshot(v, name, seen) for v in value))
    if kind in (set, frozenset):
        return (kind, frozenset(_snapshot(v, name, seen) for v in value))
    if kind is dict:
        return (
            kind,
            tuple((_snapshot(k, name, seen), _snapshot(v, name, seen)) for k, v in value.items()),
        )
    if kind in _NATIVE_TYPES:
        return _snapshot_native(value, kind, name)
    if isinstance(value, types.ModuleType):
        return ("module", value.__name__)
    if isinstance(value, type):
        if value.__module__ in _CLOCKS:
            raise _AlwaysRuns()
        methods = [v for v in vars(value).values() if isinstance(v, types.FunctionType)]
        return (id(value), tuple(_snapshot_function(m, seen) for m in methods))
    if isinstance(value, types.FunctionType):
        value = getattr(value, "_lazy_function", value)
        return (id(value), _snapshot_function(value, seen))
    if isinstance(value, types.MethodType):
        if isinstance(value.__self__, random.Random):
            return ("random", value.__name__)
        return (_snapshot(value.__func__, name, seen), _snapshot(value.__self__, name, seen))
    if isinstance(value, types.BuiltinFunctionType):
        owner = value.__self__
        if value.__module__ in _CLOCKS or value.__name__ in _LIVE_FUNCTIONS:
            raise _AlwaysRuns()
        if owner is None or isinstance(owner, (types.ModuleType, type, random.Random)):
            return ("builtin", id(value))
        return (value.__name__, _snapshot(owner, name, seen))
    raise _AlwaysRuns(f"{name} is a {kind.__name__}, which it can't compare")


def _snapshot_native(value, kind, name):
    if kind.__name__ in _LIVE_TYPES:
        raise _AlwaysRuns()
    if kind.__name__ in _CONSTANT_TYPES:
        return (kind, id(value))
    if hasattr(value, "id"):
        return (kind, tuple(_native._changes(value.id())))
    if hasattr(value, "__iter__"):
        return (kind, tuple(value))
    raise _AlwaysRuns(f"{name} is a {kind.__name__}, which it can't compare")


def _frame():
    try:
        return _native._dyn_frame_count()
    except RuntimeError:
        return 0


def _window_changes():
    window = getattr(_native, "_graphics", None)
    return None if window is None else _native._changes(window.id())


def lazy(function):
    """Runs the function only when something it uses has changed; otherwise returns the last result.

    It uses its arguments and the globals it reads. Draw into a `Graphics` made inside it and
    return that; it can't draw on the window.
    """
    signature = inspect.signature(function)
    results = {}
    last_frame = None
    warned = False

    def inputs(args, kwargs):
        bound = signature.bind(*args, **kwargs)
        bound.apply_defaults()
        seen = set()
        return (
            tuple(_snapshot(v, f"`{k}`", seen) for k, v in bound.arguments.items()),
            _snapshot_function(function, seen),
        )

    def run(args, kwargs):
        before = _window_changes()
        result = function(*args, **kwargs)
        if before is not None and _window_changes() != before:
            raise RuntimeError(
                f"{function.__name__}() is @lazy, so it can't draw on the window: "
                "draw into a create_graphics() and return it"
            )
        return result

    @functools.wraps(function)
    def wrapper(*args, **kwargs):
        nonlocal last_frame, warned
        frame = _frame()
        if frame != last_frame:
            for key in [k for k, (_, used) in results.items() if used != last_frame]:
                del results[key]
            last_frame = frame
        try:
            key = inputs(args, kwargs)
        except _AlwaysRuns as unknown:
            if unknown.reason and not warned:
                warned = True
                warnings.warn(
                    f"{function.__name__}() runs every time: {unknown.reason}", stacklevel=2
                )
            return run(args, kwargs)
        if key in results:
            result = results[key][0]
        else:
            result = run(args, kwargs)
        results[key] = (result, frame)
        return result

    wrapper._lazy_function = function
    return wrapper
