"""Processing math methods and vector/quaternion types."""
import math as _math
import random as _random
from decimal import Decimal as _Decimal
from numbers import Number as _Number
from . import processing_py as _native
from .processing_py import math as _native_math

# extend native math so glob imports work
for _name in dir(_native_math):
    if not _name.startswith("_"):
        globals()[_name] = getattr(_native_math, _name)
del _name
from math import (
    sin, cos, tan,
    atan, atan2,
    ceil, floor,
    degrees, radians,
)

Vec2 = _native_math.Vec2
Vec3 = _native_math.Vec3
Vec4 = _native_math.Vec4
Quat = _native_math.Quat
VecIter = _native_math.PyVecIter
vec2 = _native_math.vec2
vec3 = _native_math.vec3
vec4 = _native_math.vec4
quat = _native_math.quat

_NAN = float("nan")
_INF = float("inf")


def _safe_div(num, den):
    if den == 0:
        if num == 0:
            return _NAN
        return _INF if num > 0 else -_INF
    return num / den


def sq(x):
    return x * x


def pow(base, exponent):
    if base < 0 and not float(exponent).is_integer():
        return _NAN
    try:
        return base ** exponent
    except (OverflowError, ZeroDivisionError):
        return _INF


def sqrt(x):
    if x < 0:
        return _NAN
    return _math.sqrt(x)


def exp(x):
    try:
        return _math.exp(x)
    except OverflowError:
        return _INF


def log(x):
    if x == 0:
        return -_INF
    if x < 0:
        return _NAN
    return _math.log(x)


def asin(x):
    if x < -1 or x > 1:
        return _NAN
    return _math.asin(x)


def acos(x):
    if x < -1 or x > 1:
        return _NAN
    return _math.acos(x)


def round(x):
    return _math.floor(x + 0.5)


def constrain(value, low, high):
    if value < low:
        return low
    if value > high:
        return high
    return value


def lerp(start, stop, amt):
    return start + (stop - start) * amt


def norm(value, start, stop):
    return _safe_div(value - start, stop - start)


def remap(value, start1, stop1, start2, stop2, within_bounds=False):
    mapped = start2 + (stop2 - start2) * _safe_div(value - start1, stop1 - start1)
    if not within_bounds:
        return mapped
    if start2 < stop2:
        return constrain(mapped, start2, stop2)
    return constrain(mapped, stop2, start2)


def mag(*args):
    if len(args) == 2:
        a, b = args
        return sqrt(a * a + b * b)
    if len(args) == 3:
        a, b, c = args
        return sqrt(a * a + b * b + c * c)
    raise TypeError(f"mag() takes 2 or 3 arguments ({len(args)} given)")


def dist(*args):
    if len(args) == 4:
        x1, y1, x2, y2 = args
        dx, dy = x2 - x1, y2 - y1
        return sqrt(dx * dx + dy * dy)
    if len(args) == 6:
        x1, y1, z1, x2, y2, z2 = args
        dx, dy, dz = x2 - x1, y2 - y1, z2 - z1
        return sqrt(dx * dx + dy * dy + dz * dz)
    raise TypeError(f"dist() takes 4 or 6 arguments ({len(args)} given)")


def random(low=None, high=None):
    """`random()` is in [0, 1), `random(high)` in [0, high), `random(low, high)` in [low, high); `random(items)` picks one."""
    if low is None and high is None:
        return _random.random()
    if high is None:
        if not isinstance(low, _Number):
            # a dict or set is picked from by its keys or members
            items = low if hasattr(low, "__getitem__") and not hasattr(low, "keys") else list(low)
            return _random.choice(items)
        low, high = 0.0, low
    elif low is None:
        low = 0.0
    low, high = float(low), float(high)
    # also when either is not a number
    if not low < high:
        return low
    t = _random.random()
    value = low + t * (high - low)
    if not _math.isfinite(value):
        # the range is wider than the largest float
        value = low * (1.0 - t) + high * t
    if not value < high:
        value = _math.nextafter(high, low)
    return value


def random_gaussian(mean=0.0, sd=1.0):
    return _random.gauss(mean, sd)


def random_seed(seed):
    _random.seed(seed)


def _nf(num, left, right, group=False, plus=""):
    if isinstance(num, (list, tuple)):
        return [_nf(n, left, right, group, plus) for n in num]
    if num != num or num in (float("inf"), float("-inf")):
        return str(num)
    sign = "-" if num < 0 else plus
    num = abs(num)
    if right is not None:
        text = f"{num:.{int(right)}f}"
    elif float(num).is_integer():
        text = str(int(num))
    else:
        text = format(_Decimal(repr(float(num))), "f")
    whole, _, fraction = text.partition(".")
    whole = whole.zfill(int(left or 0))
    if group:
        whole = f"{int(whole):,}"
    return sign + whole + ("." + fraction if fraction else "")


def nf(num, left=None, right=None):
    """Number to text: at least `left` digits before the point (zero padded), exactly `right` after."""
    return _nf(num, left, right)


def nfc(num, right=None):
    """Like `nf()`, with commas between thousands."""
    return _nf(num, None, right, group=True)


def nfp(num, left=None, right=None):
    """Like `nf()`, with a `+` in front of positive numbers."""
    return _nf(num, left, right, plus="+")


def nfs(num, left=None, right=None):
    """Like `nf()`, with a space in front of positive numbers."""
    return _nf(num, left, right, plus=" ")


def bezier_point(a, b, c, d, t):
    u = 1.0 - t
    return a * u * u * u + 3 * b * t * u * u + 3 * c * t * t * u + d * t * t * t


def bezier_tangent(a, b, c, d, t):
    return 3 * t * t * (-a + 3 * b - 3 * c + d) + 6 * t * (a - 2 * b + c) + 3 * (-a + b)


_curve_tightness = 0.0


def curve_tightness(tightness):
    """How tightly `curve()` and `curve_vertex()` fit their points: 0 is the default curve, 1 straight lines."""
    global _curve_tightness
    _curve_tightness = tightness
    _native.curve_tightness(tightness)


# the cubic that `curve()` draws between b and c, as coefficients of t^3, t^2, t and 1
def _curve_terms(a, b, c, d):
    s = _curve_tightness
    return (
        ((s - 1) * a + (s + 3) * b - (s + 3) * c + (1 - s) * d) / 2,
        (1 - s) * a - (s + 5) * b / 2 + (s + 2) * c + (s - 1) * d / 2,
        (1 - s) * (c - a) / 2,
        b,
    )


def curve_point(a, b, c, d, t):
    t3, t2, t1, t0 = _curve_terms(a, b, c, d)
    return t3 * t * t * t + t2 * t * t + t1 * t + t0


def curve_tangent(a, b, c, d, t):
    t3, t2, t1, _ = _curve_terms(a, b, c, d)
    return 3 * t3 * t * t + 2 * t2 * t + t1
