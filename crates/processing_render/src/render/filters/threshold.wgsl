import processing::filter::{sample, FullscreenVertexOutput};

struct Params {
    level: f32,
    soften: f32,
    // 0 max(r, g, b), 1 luminance, 2 red, 3 green, 4 blue, 5 alpha, 6 mean(r, g, b)
    channel: u32,
    // 0 >=, 1 >, 2 <=, 3 <, 4 ==, 5 !=
    compare: u32,
    // 0 keep, 1 same as the result, 2 one
    alpha: u32,
    _p0: u32,
    _p1: u32,
    _p2: u32,
}
@group(1) @binding(0) var<uniform> params: Params;

fn pick(c: vec4<f32>) -> f32 {
    switch params.channel {
        case 1u: { return 0.30078125 * c.r + 0.58984375 * c.g + 0.109375 * c.b; }
        case 2u: { return c.r; }
        case 3u: { return c.g; }
        case 4u: { return c.b; }
        case 5u: { return c.a; }
        case 6u: { return (c.r + c.g + c.b) / 3.0; }
        default: { return max(c.r, max(c.g, c.b)); }
    }
}

fn hard(v: f32) -> f32 {
    let level = params.level;
    switch params.compare {
        case 1u: { return select(0.0, 1.0, v > level); }
        case 2u: { return select(0.0, 1.0, v <= level); }
        case 3u: { return select(0.0, 1.0, v < level); }
        case 4u: { return select(0.0, 1.0, v == level); }
        case 5u: { return select(0.0, 1.0, v != level); }
        default: { return select(0.0, 1.0, v >= level); }
    }
}

// the same test with a falloff `soften` wide, centered on the level
fn soft(v: f32) -> f32 {
    let half_width = params.soften * 0.5;
    let above = smoothstep(params.level - half_width, params.level + half_width, v);
    let near = 1.0 - smoothstep(0.0, half_width, abs(v - params.level));
    switch params.compare {
        case 2u, 3u: { return 1.0 - above; }
        case 4u: { return near; }
        case 5u: { return 1.0 - near; }
        default: { return above; }
    }
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let c = sample(in.uv);
    let picked = pick(c);
    var v = hard(picked);
    if params.soften > 0.0 {
        v = soft(picked);
    }
    var a = c.a;
    if params.alpha == 1u {
        a = v;
    } else if params.alpha == 2u {
        a = 1.0;
    }
    return vec4<f32>(v, v, v, a);
}
