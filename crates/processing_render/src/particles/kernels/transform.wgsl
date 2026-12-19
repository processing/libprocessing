struct Params {
    translate: vec3<f32>,
    rotation_angle: f32,
    rotation_axis: vec3<f32>,
    scale: vec3<f32>,
}

@group(0) @binding(0) var<storage, read_write> position: array<vec3<f32>>;
@group(0) @binding(1) var<uniform> params: Params;

fn rotate(p: vec3<f32>, axis: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return p * c + cross(axis, p) * s + axis * dot(axis, p) * (1.0 - c);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let count = arrayLength(&position);
    if i >= count {
        return;
    }

    var p = position[i] * params.scale;

    let axis_len = length(params.rotation_axis);
    if axis_len > 1.0e-6 && abs(params.rotation_angle) > 1.0e-8 {
        p = rotate(p, params.rotation_axis / axis_len, params.rotation_angle);
    }

    position[i] = p + params.translate;
}
