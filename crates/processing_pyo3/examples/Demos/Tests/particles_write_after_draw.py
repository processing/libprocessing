"""Positions written between draws: points in the top corners, spheres in the bottom ones."""
from processing_py import *

N = 8
p = None
position = None
particle = None
mat = None


def grid(cx, cy):
    return [[cx + (i % N - N / 2) * 0.5, cy + (i // N - N / 2) * 0.5, 0.0] for i in range(N * N)]


def setup():
    global p, position, particle, mat
    size(600, 600)
    mode_3d()
    p = create_particles(N * N, attributes=[Attribute.position()])
    particle = Geometry.sphere(0.15, 8, 6)
    mat = create_material(albedo=(1.0, 0.8, 0.2, 1.0))
    position = p.buffer("position")


def draw():
    camera_position(0.0, 0.0, 16.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(10)
    ambient_light(1.0, 1.0)
    stroke(255)

    position.write(grid(-3.0, 3.0))
    material(mat)
    particles(p, particle)
    position.write(grid(3.0, 3.0))
    particles(p, particle)

    position.write(grid(-3.0, -3.0))
    particles(p)
    position.write(grid(3.0, -3.0))
    particles(p)


run()
