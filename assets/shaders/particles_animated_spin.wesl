struct Params {
    dt: f32,
}

@group(0) @binding(0) var<storage, read_write> position: array<vec3<f32>>;
@group(0) @binding(1) var<uniform> params: Params;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let count = arrayLength(&position);
    if i >= count {
        return;
    }
    let cs = cos(params.dt);
    let sn = sin(params.dt);
    let x = position[i].x;
    let z = position[i].z;
    position[i].x = x * cs - z * sn;
    position[i].z = x * sn + z * cs;
}
