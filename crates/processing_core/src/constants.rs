pub const CORNER: &str = "corner";
pub const CORNERS: &str = "corners";
pub const RADIUS: &str = "radius";
pub const DIAMETER: &str = CENTER; // ellipse_mode alias for CENTER
pub const CENTER: &str = "center"; // also the middle mouse button

pub const ROUND: &str = "round"; // caps and joins
pub const SQUARE: &str = "square";
pub const PROJECT: &str = "project";
pub const MITER: &str = "miter";
pub const BEVEL: &str = "bevel";

pub const POLYGON: &str = "polygon";
pub const POINTS: &str = "points";
pub const LINES: &str = "lines";
pub const TRIANGLES: &str = "triangles";
pub const TRIANGLE_FAN: &str = "triangle_fan";
pub const TRIANGLE_STRIP: &str = "triangle_strip";
pub const QUADS: &str = "quads";
pub const QUAD_STRIP: &str = "quad_strip";
pub const LINE_STRIP: &str = "line_strip"; // geometry topology; no begin_shape equivalent

pub const OPEN: &str = "open";
pub const CHORD: &str = "chord";
pub const PIE: &str = "pie";
pub const CLOSE: bool = true;

pub const LEFT: &str = "left";
pub const RIGHT: &str = "right";

pub const TOP: &str = "top"; // vertical text align
pub const BOTTOM: &str = "bottom";
pub const BASELINE: &str = "baseline";

pub const NORMAL: &str = "normal"; // text style, texture mode
pub const IMAGE: &str = "image"; // texture mode
pub const ITALIC: &str = "italic";
pub const BOLD: &str = "bold";
pub const BOLD_ITALIC: &str = "bold_italic";

pub const ENABLE_STROKE_PERSPECTIVE: &str = "enable_stroke_perspective"; // hint
pub const DISABLE_STROKE_PERSPECTIVE: &str = "disable_stroke_perspective";
pub const ENABLE_DEPTH_TEST: &str = "enable_depth_test";
pub const DISABLE_DEPTH_TEST: &str = "disable_depth_test";
pub const ENABLE_DEPTH_MASK: &str = "enable_depth_mask";
pub const DISABLE_DEPTH_MASK: &str = "disable_depth_mask";
pub const ENABLE_DEPTH_SORT: &str = "enable_depth_sort";
pub const DISABLE_DEPTH_SORT: &str = "disable_depth_sort";

pub const WORD: &str = "word"; // text wrap mode
pub const CHAR: &str = "char";

pub const NEAREST: &str = "nearest";
pub const CLAMP: &str = "clamp";
pub const REPEAT: &str = "repeat";
pub const MIRROR: &str = "mirror";

pub const RED: &str = "red"; // threshold channel, with MAX and MEAN
pub const GREEN: &str = "green";
pub const BLUE: &str = "blue";
pub const ALPHA: &str = "alpha";
pub const LUMINANCE: &str = "luminance";

pub const KEEP: &str = "keep"; // threshold alpha
pub const SAME: &str = "same";
pub const ONE: &str = "one";

pub const SRGB: &str = "srgb";
pub const LINEAR: &str = "linear"; // also the Sampler filter
pub const HSL: &str = "hsl";
pub const HSV: &str = "hsv";
pub const HWB: &str = "hwb";
pub const OKLAB: &str = "oklab";
pub const OKLCH: &str = "oklch";
pub const LAB: &str = "lab";
pub const LCH: &str = "lch";
pub const XYZ: &str = "xyz";
// Processing's names for the same spaces
pub const RGB: &str = SRGB;
pub const HSB: &str = HSV;

// texture formats
pub const RGBA8_SRGB: &str = "rgba8_srgb";
pub const RGBA8: &str = "rgba8";
pub const RGBA16F: &str = "rgba16f";
pub const RGBA32F: &str = "rgba32f";
pub const R8: &str = "r8";
pub const RG8: &str = "rg8";
pub const R16F: &str = "r16f";
pub const RG16F: &str = "rg16f";
pub const R32F: &str = "r32f";
pub const RG32F: &str = "rg32f";

pub const ARROW: &str = "arrow";
pub const CROSS: &str = "cross";
pub const HAND: &str = "hand";
pub const MOVE: &str = "move";
pub const TEXT: &str = "text";
pub const WAIT: &str = "wait";

pub const PBR_NEUTRAL: &str = "pbr_neutral"; // tonemapping
pub const AGX: &str = "agx";
pub const ACES: &str = "aces";
pub const TONY_MC_MAPFACE: &str = "tony_mc_mapface";
pub const BLENDER_FILMIC: &str = "blender_filmic";
pub const REINHARD: &str = "reinhard";
pub const REINHARD_LUMINANCE: &str = "reinhard_luminance";
pub const SOMEWHAT_BORING_DISPLAY_TRANSFORM: &str = "somewhat_boring_display_transform";

pub const MAP: &str = "map";
pub const COMBINE: &str = "combine";
pub const MIX: &str = "mix";
pub const LOOKUP: &str = "lookup";
pub const REDUCE: &str = "reduce";
pub const EXTRACT: &str = "extract";
pub const PACK: &str = "pack";
pub const GENERATE: &str = "generate";
pub const NEIGHBOR: &str = "neighbor";
pub const FIND_NEIGHBORS: &str = "find_neighbors";

pub const COUNT: &str = "count";
pub const DENSITY: &str = "density";

pub const CONSTANT: &str = "constant";
pub const SMOOTHSTEP: &str = "smoothstep";
pub const QUADRATIC: &str = "quadratic";
pub const CUBIC: &str = "cubic";
pub const INVERSE: &str = "inverse";
pub const INVERSE_SQUARE: &str = "inverse_square";

pub const AFFINE: &str = "affine";
pub const ABS: &str = "abs";
pub const NEGATE: &str = "negate";
pub const FLOOR: &str = "floor";
pub const NORMALIZE: &str = "normalize";
pub const LIMIT: &str = "limit";
pub const SQRT: &str = "sqrt";
pub const GREATER: &str = "greater";
pub const LESS: &str = "less";
pub const GEQ: &str = "geq";
pub const LEQ: &str = "leq";
pub const EQ: &str = "eq";
pub const NEQ: &str = "neq";

pub const ADD: &str = "add";
pub const SUB: &str = "sub";
pub const MUL: &str = "mul";
pub const DIV: &str = "div";
pub const POW: &str = "pow";

pub const LENGTH: &str = "length";
pub const SUM: &str = "sum";
pub const SUMSQ: &str = "sumsq";
pub const MEAN: &str = "mean";
pub const MIN: &str = "min";
pub const MAX: &str = "max";

pub const UNIFORM: &str = "uniform";
pub const SIGNED: &str = "signed";
pub const GAUSSIAN: &str = "gaussian";

pub const NOISE: &str = "noise";
pub const TRANSFORM: &str = "transform";
pub const ATTRACT: &str = "attract";
pub const DRAG: &str = "drag";
pub const VORTEX: &str = "vortex";
pub const FORCE: &str = "force";
pub const INTEGRATE: &str = "integrate";
pub const AGE: &str = "age";
pub const IMPULSE: &str = "impulse";
pub const ORIENT: &str = "orient";
pub const FIELD: &str = "field";
pub const BOUNDS_SPHERE: &str = "bounds_sphere";
pub const BOUNDS_BOX: &str = "bounds_box";
pub const SCATTER_SURFACE: &str = "scatter_surface";
pub const SCATTER_VOLUME: &str = "scatter_volume";

// Particle attributes; `NORMAL` and `AGE` above name theirs.
pub const POSITION: &str = "position";
pub const VELOCITY: &str = "velocity";
pub const COLOR: &str = "color";
pub const UV: &str = "uv";
pub const ROTATION: &str = "rotation";
pub const SCALE: &str = "scale";
pub const LIFE: &str = "life";

pub const PI: f32 = std::f32::consts::PI;
pub const TWO_PI: f32 = std::f32::consts::TAU;
pub const HALF_PI: f32 = std::f32::consts::FRAC_PI_2;
pub const QUARTER_PI: f32 = std::f32::consts::FRAC_PI_4;
pub const THIRD_PI: f32 = std::f32::consts::FRAC_PI_3;
pub const TAU: f32 = std::f32::consts::TAU;
pub const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
pub const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;

pub const EPSILON: f32 = 0.0001;
pub const MAX_FLOAT: f32 = f32::MAX;
pub const MIN_FLOAT: f32 = -f32::MAX;
pub const MAX_INT: i32 = i32::MAX;
pub const MIN_INT: i32 = i32::MIN;

// Key codes are GLFW values, mapped to Bevy `KeyCode`s by `processing_input::keys`.

pub const KEY_A: u32 = 65;
pub const KEY_B: u32 = 66;
pub const KEY_C: u32 = 67;
pub const KEY_D: u32 = 68;
pub const KEY_E: u32 = 69;
pub const KEY_F: u32 = 70;
pub const KEY_G: u32 = 71;
pub const KEY_H: u32 = 72;
pub const KEY_I: u32 = 73;
pub const KEY_J: u32 = 74;
pub const KEY_K: u32 = 75;
pub const KEY_L: u32 = 76;
pub const KEY_M: u32 = 77;
pub const KEY_N: u32 = 78;
pub const KEY_O: u32 = 79;
pub const KEY_P: u32 = 80;
pub const KEY_Q: u32 = 81;
pub const KEY_R: u32 = 82;
pub const KEY_S: u32 = 83;
pub const KEY_T: u32 = 84;
pub const KEY_U: u32 = 85;
pub const KEY_V: u32 = 86;
pub const KEY_W: u32 = 87;
pub const KEY_X: u32 = 88;
pub const KEY_Y: u32 = 89;
pub const KEY_Z: u32 = 90;

pub const KEY_0: u32 = 48;
pub const KEY_1: u32 = 49;
pub const KEY_2: u32 = 50;
pub const KEY_3: u32 = 51;
pub const KEY_4: u32 = 52;
pub const KEY_5: u32 = 53;
pub const KEY_6: u32 = 54;
pub const KEY_7: u32 = 55;
pub const KEY_8: u32 = 56;
pub const KEY_9: u32 = 57;

pub const SPACE: u32 = 32;
pub const QUOTE: u32 = 39;
pub const COMMA: u32 = 44;
pub const MINUS: u32 = 45;
pub const PERIOD: u32 = 46;
pub const SLASH: u32 = 47;
pub const SEMICOLON: u32 = 59;
pub const EQUAL: u32 = 61;
pub const BRACKET_LEFT: u32 = 91;
pub const BACKSLASH: u32 = 92;
pub const BRACKET_RIGHT: u32 = 93;
pub const BACKQUOTE: u32 = 96;

pub const ESCAPE: u32 = 256;
pub const ESC: u32 = ESCAPE;
pub const ENTER: u32 = 257;
pub const RETURN: u32 = ENTER;
pub const TAB: u32 = 258;
pub const BACKSPACE: u32 = 259;
pub const INSERT: u32 = 260;
pub const DELETE: u32 = 261;
pub const UP_ARROW: u32 = 265;
pub const DOWN_ARROW: u32 = 264;
pub const LEFT_ARROW: u32 = 263;
pub const RIGHT_ARROW: u32 = 262;
pub const PAGE_UP: u32 = 266;
pub const PAGE_DOWN: u32 = 267;
pub const HOME: u32 = 268;
pub const END: u32 = 269;

// either side; `key_code` reports these for both
pub const SHIFT: u32 = 16;
pub const CONTROL: u32 = 17;
pub const ALT: u32 = 18;
pub const SUPER: u32 = 157;

// one side, for `key_is_down`
pub const SHIFT_LEFT: u32 = 340;
pub const CONTROL_LEFT: u32 = 341;
pub const ALT_LEFT: u32 = 342;
pub const SUPER_LEFT: u32 = 343;

pub const F1: u32 = 290;
pub const F2: u32 = 291;
pub const F3: u32 = 292;
pub const F4: u32 = 293;
pub const F5: u32 = 294;
pub const F6: u32 = 295;
pub const F7: u32 = 296;
pub const F8: u32 = 297;
pub const F9: u32 = 298;
pub const F10: u32 = 299;
pub const F11: u32 = 300;
pub const F12: u32 = 301;
pub const F13: u32 = 302;
pub const F14: u32 = 303;
pub const F15: u32 = 304;
pub const F16: u32 = 305;
pub const F17: u32 = 306;
pub const F18: u32 = 307;
pub const F19: u32 = 308;
pub const F20: u32 = 309;
pub const F21: u32 = 310;
pub const F22: u32 = 311;
pub const F23: u32 = 312;
pub const F24: u32 = 313;
pub const F25: u32 = 314;

pub const CAPS_LOCK: u32 = 280;
pub const SCROLL_LOCK: u32 = 281;
pub const NUM_LOCK: u32 = 282;
pub const PRINT_SCREEN: u32 = 283;
pub const PAUSE: u32 = 284;

pub const NUMPAD_0: u32 = 320;
pub const NUMPAD_1: u32 = 321;
pub const NUMPAD_2: u32 = 322;
pub const NUMPAD_3: u32 = 323;
pub const NUMPAD_4: u32 = 324;
pub const NUMPAD_5: u32 = 325;
pub const NUMPAD_6: u32 = 326;
pub const NUMPAD_7: u32 = 327;
pub const NUMPAD_8: u32 = 328;
pub const NUMPAD_9: u32 = 329;
pub const NUMPAD_DECIMAL: u32 = 330;
pub const NUMPAD_DIVIDE: u32 = 331;
pub const NUMPAD_MULTIPLY: u32 = 332;
pub const NUMPAD_SUBTRACT: u32 = 333;
pub const NUMPAD_ADD: u32 = 334;
pub const NUMPAD_ENTER: u32 = 335;
pub const NUMPAD_EQUAL: u32 = 336;

pub const SHIFT_RIGHT: u32 = 344;
pub const CONTROL_RIGHT: u32 = 345;
pub const ALT_RIGHT: u32 = 346;
pub const SUPER_RIGHT: u32 = 347;
pub const CONTEXT_MENU: u32 = 348;
