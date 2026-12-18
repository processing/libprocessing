"""Buffer writes ordered around a kernel, draws and a mid-frame update: a grid in each corner, none in the middle."""
from processing_py import *

N = 6
a = None
b = None
c = None
copy = None
q = None


def grid(cx, cy):
    return [[cx + (i % N - N / 2) * 30.0, cy + (i // N - N / 2) * 30.0, 0.0] for i in range(N * N)]


def setup():
    global a, b, c, copy, q
    size(600, 600)
    a = create_particles(N * N, attributes=[Attribute.position()])
    b = create_particles(N * N, attributes=[Attribute.position()])
    c = create_particles(N * N, attributes=[Attribute.position()])
    q = create_graphics(4, 4)
    copy = create_compute(create_shader("""
@group(0) @binding(0) var<storage, read> source: array<vec3<f32>>;
@group(0) @binding(1) var<storage, read_write> destination: array<vec3<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x < arrayLength(&destination) {
        destination[gid.x] = source[gid.x];
    }
}
"""))
    copy.set(source=a.buffer("position"), destination=b.buffer("position"))


def draw():
    background(10)

    q.begin_draw()
    q.background(0)
    q.end_draw()

    a.buffer("position").write(grid(150.0, 150.0))
    particles(a)
    a.buffer("position").write(grid(450.0, 150.0))
    copy.dispatch((N * N + 63) // 64, 1, 1)
    a.buffer("position").write(grid(150.0, 450.0))
    particles(b)
    particles(a)

    c.buffer("position").write(grid(-1000.0, -1000.0))
    particles(c)
    c.buffer("position").write(grid(300.0, 300.0))
    q.load_pixels()
    c.buffer("position").write(grid(450.0, 450.0))
    particles(c)


run()
