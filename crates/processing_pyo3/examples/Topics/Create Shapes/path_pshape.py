# PathPShape
#
# A simple path using a retained geometry
from processing_py import *

# The retained geometry
path = None


def setup():
    global path
    size(640, 360)

    # Everything drawn inside the "with" block is stored in the geometry
    path = create_geometry()
    with path:
        # Set fill and stroke
        no_fill()
        stroke(1.0)
        stroke_weight(2)

        begin_shape()
        x = 0
        # Calculate the path as a sine wave
        a = 0.0
        while a < TWO_PI:
            vertex(x, sin(a) * 100)
            x += 5
            a += 0.1
        # The path is complete
        end_shape()


def draw():
    background(0.2)
    # Draw the path at the mouse location
    translate(mouse_x, mouse_y)
    # A white fill shows the geometry in its own colors
    fill(1.0)
    draw_geometry(path)


run()
