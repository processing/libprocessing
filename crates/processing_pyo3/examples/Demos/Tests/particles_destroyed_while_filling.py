"""Particles dropped while a draw still fills from their colours: a grid of red spheres."""
import gc

from processing_py import *

N = 4
shapes = None
sphere = None


def setup():
    global shapes, sphere
    size(200, 200)
    mode_3d()
    shapes = create_particles(N * N, attributes=[Attribute.position()])
    shapes.buffer("position").write(
        [[(i % N - 1.5) * 1.2, (i // N - 1.5) * 1.2, 0.0] for i in range(N * N)]
    )
    sphere = Geometry.sphere(0.4, 12, 8)


def draw():
    camera_position(0.0, 0.0, 10.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(20)
    ambient_light(1.0, 1.0)
    no_stroke()
    colours = create_particles(N * N, attributes=[Attribute.color()])
    colours.buffer("color").write([[1.0, 0.0, 0.0, 1.0]] * (N * N))
    fill(colours.buffer("color"))
    particles(shapes, sphere)
    del colours
    gc.collect()


run()
