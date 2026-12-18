use processing::prelude::BlendMode;
use processing::prelude::constants as c;
use pyo3::prelude::*;
use pyo3::types::PyModule;

use crate::PyBlendMode;

macro_rules! add {
    ($m:expr, $($name:ident),+ $(,)?) => {
        $( $m.add(stringify!($name), c::$name)?; )+
    };
}

pub fn register(m: &Bound<'_, PyModule>) -> PyResult<()> {
    add!(m, ROUND, SQUARE, PROJECT, MITER, BEVEL);
    add!(
        m,
        POLYGON,
        POINTS,
        LINES,
        TRIANGLES,
        TRIANGLE_FAN,
        TRIANGLE_STRIP,
        QUADS,
        QUAD_STRIP,
        LINE_STRIP
    );
    add!(m, CORNER, CORNERS, CENTER, RADIUS, DIAMETER);
    add!(m, OPEN, CHORD, PIE, CLOSE);

    m.add("INVERT", crate::filter::INVERT_U8)?;
    m.add("GRAY", crate::filter::GRAY_U8)?;
    m.add("THRESHOLD", crate::filter::THRESHOLD_U8)?;
    m.add("POSTERIZE", crate::filter::POSTERIZE_U8)?;
    m.add("BLUR", crate::filter::BLUR_U8)?;
    m.add("ERODE", crate::filter::ERODE_U8)?;
    m.add("DILATE", crate::filter::DILATE_U8)?;

    #[cfg(feature = "video")]
    {
        m.add("H264", crate::video::H264)?;
        m.add("HEVC", crate::video::HEVC)?;
        m.add("VP9", crate::video::VP9)?;
        m.add("AV1", crate::video::AV1)?;
    }

    add!(m, LEFT, RIGHT);
    // text align (LEFT/RIGHT/CENTER above), style, and wrap constants
    add!(m, TOP, BOTTOM, BASELINE);
    add!(m, NORMAL, ITALIC, BOLD, BOLD_ITALIC);
    add!(m, IMAGE);
    add!(m, ENABLE_STROKE_PERSPECTIVE, DISABLE_STROKE_PERSPECTIVE);
    add!(m, ENABLE_DEPTH_TEST, DISABLE_DEPTH_TEST);
    add!(m, ENABLE_DEPTH_MASK, DISABLE_DEPTH_MASK);
    add!(m, ENABLE_DEPTH_SORT, DISABLE_DEPTH_SORT);
    add!(m, WORD, CHAR);
    add!(m, NEAREST, CLAMP, REPEAT, MIRROR);
    add!(m, RED, GREEN, BLUE, ALPHA, LUMINANCE);
    add!(m, KEEP, SAME, ONE);
    add!(m, SRGB, LINEAR, HSL, HSV, HWB, OKLAB, OKLCH, LAB, LCH, XYZ);
    add!(m, RGB, HSB);
    add!(m, ARROW, CROSS, HAND, MOVE, TEXT, WAIT);
    add!(
        m,
        PBR_NEUTRAL,
        AGX,
        ACES,
        TONY_MC_MAPFACE,
        BLENDER_FILMIC,
        REINHARD,
        REINHARD_LUMINANCE,
        SOMEWHAT_BORING_DISPLAY_TRANSFORM
    );
    add!(
        m, PI, TWO_PI, HALF_PI, QUARTER_PI, THIRD_PI, TAU, DEG_TO_RAD, RAD_TO_DEG
    );
    add!(m, EPSILON, MAX_FLOAT, MIN_FLOAT, MAX_INT, MIN_INT);

    add!(
        m, MAP, COMBINE, MIX, LOOKUP, REDUCE, EXTRACT, PACK, GENERATE
    );
    add!(m, AFFINE, ABS, NEGATE, FLOOR, SQRT, NORMALIZE, LIMIT);
    add!(m, GREATER, LESS, GEQ, LEQ, EQ, NEQ);
    add!(m, SUB, MUL, DIV, POW);
    add!(m, LENGTH, SUM, SUMSQ, MEAN, MIN, MAX);
    add!(m, UNIFORM, SIGNED, GAUSSIAN);
    add!(m, NEIGHBOR, FIND_NEIGHBORS);
    add!(m, COUNT, DENSITY);
    add!(
        m,
        CONSTANT,
        SMOOTHSTEP,
        QUADRATIC,
        CUBIC,
        INVERSE,
        INVERSE_SQUARE
    );
    add!(
        m,
        NOISE,
        TRANSFORM,
        ATTRACT,
        DRAG,
        VORTEX,
        FORCE,
        INTEGRATE,
        AGE,
        IMPULSE,
        ORIENT,
        FIELD,
        BOUNDS_SPHERE,
        BOUNDS_BOX
    );

    add!(
        m, KEY_A, KEY_B, KEY_C, KEY_D, KEY_E, KEY_F, KEY_G, KEY_H, KEY_I, KEY_J, KEY_K, KEY_L,
        KEY_M, KEY_N, KEY_O, KEY_P, KEY_Q, KEY_R, KEY_S, KEY_T, KEY_U, KEY_V, KEY_W, KEY_X, KEY_Y,
        KEY_Z
    );
    add!(
        m, KEY_0, KEY_1, KEY_2, KEY_3, KEY_4, KEY_5, KEY_6, KEY_7, KEY_8, KEY_9
    );
    add!(
        m,
        SPACE,
        QUOTE,
        COMMA,
        MINUS,
        PERIOD,
        SLASH,
        SEMICOLON,
        EQUAL,
        BRACKET_LEFT,
        BACKSLASH,
        BRACKET_RIGHT,
        BACKQUOTE
    );
    add!(
        m,
        ESCAPE,
        ESC,
        ENTER,
        RETURN,
        TAB,
        BACKSPACE,
        INSERT,
        DELETE,
        UP_ARROW,
        DOWN_ARROW,
        LEFT_ARROW,
        RIGHT_ARROW,
        PAGE_UP,
        PAGE_DOWN,
        HOME,
        END
    );
    add!(
        m,
        CAPS_LOCK,
        SCROLL_LOCK,
        NUM_LOCK,
        PRINT_SCREEN,
        PAUSE,
        CONTEXT_MENU
    );
    add!(m, SHIFT, CONTROL, ALT, SUPER);
    add!(m, SHIFT_LEFT, CONTROL_LEFT, ALT_LEFT, SUPER_LEFT);
    add!(m, SHIFT_RIGHT, CONTROL_RIGHT, ALT_RIGHT, SUPER_RIGHT);
    add!(
        m, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15, F16, F17, F18, F19,
        F20, F21, F22, F23, F24, F25
    );
    add!(
        m,
        NUMPAD_0,
        NUMPAD_1,
        NUMPAD_2,
        NUMPAD_3,
        NUMPAD_4,
        NUMPAD_5,
        NUMPAD_6,
        NUMPAD_7,
        NUMPAD_8,
        NUMPAD_9,
        NUMPAD_DECIMAL,
        NUMPAD_DIVIDE,
        NUMPAD_MULTIPLY,
        NUMPAD_SUBTRACT,
        NUMPAD_ADD,
        NUMPAD_ENTER,
        NUMPAD_EQUAL
    );

    // Objects rather than strings, passed straight to blend_mode().
    m.add("BLEND", PyBlendMode::from_preset(BlendMode::Blend))?;
    m.add("ADD", PyBlendMode::from_preset(BlendMode::Add))?;
    m.add("SUBTRACT", PyBlendMode::from_preset(BlendMode::Subtract))?;
    m.add("DARKEST", PyBlendMode::from_preset(BlendMode::Darkest))?;
    m.add("LIGHTEST", PyBlendMode::from_preset(BlendMode::Lightest))?;
    m.add(
        "DIFFERENCE",
        PyBlendMode::from_preset(BlendMode::Difference),
    )?;
    m.add("EXCLUSION", PyBlendMode::from_preset(BlendMode::Exclusion))?;
    m.add("MULTIPLY", PyBlendMode::from_preset(BlendMode::Multiply))?;
    m.add("SCREEN", PyBlendMode::from_preset(BlendMode::Screen))?;
    m.add("REPLACE", PyBlendMode::from_preset(BlendMode::Replace))?;
    // also the `filter(OPAQUE)` constant
    m.add("OPAQUE", PyBlendMode::from_preset(BlendMode::Opaque))?;
    m.add(
        "PREMULTIPLIED",
        PyBlendMode::from_preset(BlendMode::Premultiplied),
    )?;

    Ok(())
}
