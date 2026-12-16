"""A material's colour buffer rewritten between draws: left grid red, right grid blue."""
from processing_py import *

N = 6
left = None
right = None
source = None
mat = None
particle = None


def grid(cx):
    return [[cx + (i % N - N / 2) * 0.6, (i // N - N / 2) * 0.6, 0.0] for i in range(N * N)]


def setup():
    global left, right, source, mat, particle
    size(400, 200)
    mode_3d()
    left = create_particles(N * N, attributes=[Attribute.position()])
    right = create_particles(N * N, attributes=[Attribute.position()])
    source = create_particles(N * N, attributes=[Attribute.color()])
    left.buffer("position").write(grid(-3.0))
    right.buffer("position").write(grid(3.0))
    mat = create_material(albedo=source.buffer("color"))
    mat.unlit()
    particle = Geometry.sphere(0.2, 8, 6)


def draw():
    camera_position(0.0, 0.0, 10.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(10)
    no_stroke()
    material(mat)
    source.buffer("color").write([[1.0, 0.0, 0.0, 1.0]] * (N * N))
    particles(left, particle)
    source.buffer("color").write([[0.0, 0.0, 1.0, 1.0]] * (N * N))
    particles(right, particle)


run()
