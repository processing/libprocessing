struct Params {
    dt: f32,
    max_speed: f32,
    bound: f32,
    _pad: f32,
}

@group(0) @binding(0) var<storage, read_write> position: array<vec3<f32>>;
@group(0) @binding(1) var<storage, read_write> velocity: array<vec3<f32>>;
@group(0) @binding(2) var<storage, read_write> steer: array<vec3<f32>>;
@group(0) @binding(3) var<storage, read_write> rotation: array<vec4<f32>>;
@group(0) @binding(4) var<uniform> params: Params;

// shortest-arc quaternion rotating the mesh's +Z axis onto dir
fn quat_z_to(dir: vec3<f32>) -> vec4<f32> {
    let z = vec3<f32>(0.0, 0.0, 1.0);
    let d = dot(z, dir);
    if d < -0.9999 { return vec4<f32>(0.0, 1.0, 0.0, 0.0); }
    return normalize(vec4<f32>(cross(z, dir), 1.0 + d));
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let count = arrayLength(&position);
    if i >= count { return; }

    var pos = position[i];
    var vel = velocity[i];
    let force = steer[i];

    vel = vel + force * params.dt;
    let speed = length(vel);
    if speed > params.max_speed { vel = vel * (params.max_speed / speed); }
    pos = pos + vel * params.dt;

    // wrap into [-bound, bound]: ((p + b) mod 2b + 2b) mod 2b - b
    let span = 2.0 * params.bound;
    pos = ((pos + params.bound) % span + span) % span - params.bound;

    position[i] = pos;
    velocity[i] = vel;

    if speed > 1e-6 {
        let q = quat_z_to(vel / speed);
        rotation[i] = q;
    }
}
