"""Kernels move particles between draws: spheres in the top corners, points in the bottom ones."""
from processing_py import *

N = 8
p = None
position = None
particle = None
mat = None
shift = None


def grid(cx, cy):
    return [[cx + (i % N - N / 2) * 0.5, cy + (i // N - N / 2) * 0.5, 0.0] for i in range(N * N)]


def setup():
    global p, position, particle, mat, shift
    size(600, 600)
    mode_3d()
    p = create_particles(N * N, attributes=[Attribute.position()])
    particle = Geometry.sphere(0.15, 8, 6)
    mat = create_material(albedo=(1.0, 0.8, 0.2, 1.0))
    position = p.buffer("position")
    shift = create_compute(create_shader("""
struct Params {
    dx: f32,
    dy: f32,
}

@group(0) @binding(0) var<storage, read_write> position: array<f32>;
@group(0) @binding(1) var<uniform> params: Params;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if i >= arrayLength(&position) / 3u {
        return;
    }
    position[i * 3u + 0u] += params.dx;
    position[i * 3u + 1u] += params.dy;
}
"""))


def draw():
    camera_position(0.0, 0.0, 16.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(10)
    ambient_light(1.0, 1.0)
    stroke(255)

    position.write(grid(-3.0, 3.0))
    particles(p)
    shift.set(dx=6.0, dy=0.0)
    p.apply(shift)
    particles(p)

    shift.set(dx=-6.0, dy=0.0)
    p.apply(shift)
    shift.set(dx=0.0, dy=-6.0)
    p.apply(shift)
    material(mat)
    particles(p, particle)
    shift.set(dx=6.0, dy=0.0)
    p.apply(shift)
    particles(p, particle)


run()
