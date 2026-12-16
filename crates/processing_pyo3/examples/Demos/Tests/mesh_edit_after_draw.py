"""A mesh flattened between draws: a box on the left, nothing on the right."""
from processing_py import *

shape = None


def setup():
    global shape
    size(300, 160)
    mode_3d()


def draw():
    global shape
    camera_position(0.0, 0.0, 300.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(40)
    ambient_light(1.0, 1.0)
    no_stroke()
    fill(230, 120, 40)
    shape = Geometry.box(60.0, 60.0, 60.0)
    push_matrix()
    translate(-70.0, 0.0, 0.0)
    rotate_y(0.6)
    draw_geometry(shape)
    pop_matrix()
    for i in range(shape.vertex_count()):
        shape.set_vertex(i, 0.0, 0.0, 0.0)
    push_matrix()
    translate(70.0, 0.0, 0.0)
    draw_geometry(shape)
    pop_matrix()


run()
