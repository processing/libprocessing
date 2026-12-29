# PolygonPShape
#
# Using a retained geometry to display a custom polygon.
from processing_py import *

# The retained geometry
star = None


def setup():
    global star
    size(640, 360)

    # Everything drawn inside the "with" block is stored in the geometry
    star = create_geometry()
    with star:
        # You can set fill and stroke
        fill(0.4)
        stroke(1.0)
        stroke_weight(2)
        # Here, we are hardcoding a series of vertices
        begin_shape()
        vertex(0, -50)
        vertex(14, -20)
        vertex(47, -15)
        vertex(23, 7)
        vertex(29, 40)
        vertex(0, 25)
        vertex(-29, 40)
        vertex(-23, 7)
        vertex(-47, -15)
        vertex(-14, -20)
        end_shape(CLOSE)


def draw():
    background(0.2)
    # We can use translate to move the geometry
    translate(mouse_x, mouse_y)
    # A white fill shows the geometry in its own colors
    fill(1.0)
    draw_geometry(star)


run()
