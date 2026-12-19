import processing::particles::falloff;

struct Params {
    center: vec3<f32>,
    radius: f32,
    position_kick: f32,
    velocity_kick: f32,
    falloff_mode: u32,
    _pad: u32,
}

@group(0) @binding(0) var<storage, read_write> position: array<vec3<f32>>;
@group(0) @binding(1) var<storage, read_write> velocity: array<vec3<f32>>;
@group(0) @binding(2) var<uniform> params: Params;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let count = arrayLength(&position);
    if i >= count { return; }

    let pos = position[i];
    let diff = pos - params.center;
    let d2 = dot(diff, diff);
    let r2 = params.radius * params.radius;
    if d2 > r2 || d2 < 0.000001 { return; }

    let d = sqrt(d2);
    let dir = diff / d;

    let fall = falloff(d, params.radius, params.falloff_mode);

    let pos_push = dir * (params.position_kick * fall);
    let vel_push = dir * (params.velocity_kick * fall);

    position[i] = position[i] + pos_push;
    velocity[i] = velocity[i] + vel_push;
}
