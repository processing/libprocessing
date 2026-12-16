"""Depth survives a readback and offscreen draws: the red box stays in front of the blue one."""
from processing_py import *

g = None


def setup():
    global g
    size(400, 300)
    mode_3d()
    g = create_graphics(64, 64)


def draw():
    camera_position(0.0, 0.0, 400.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(0)
    no_stroke()

    fill(255, 0, 0)
    push_matrix()
    translate(0.0, 0.0, 60.0)
    box(80.0, 80.0, 80.0)
    pop_matrix()

    load_pixels()
    for _ in range(5):
        g.begin_draw()
        g.background(255, 0, 0)
        g.end_draw()

    fill(0, 0, 255)
    push_matrix()
    translate(0.0, 0.0, -60.0)
    box(200.0, 200.0, 20.0)
    pop_matrix()


run()
