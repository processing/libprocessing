# GroupPShape
#
# How to group multiple shapes into one geometry
from processing_py import *

# A geometry that holds the star and the path
group = None
# A geometry of its own for the rectangle, so it can turn separately
rectangle = None


def setup():
    global group, rectangle
    size(640, 360)

    # Everything drawn inside the "with" block is stored in the geometry
    group = create_geometry()
    with group:
        no_fill()
        stroke(1.0)

        # Make a polygon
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

        # Make a path
        begin_shape()
        a = -PI
        while a < 0:
            r = random(60, 70)
            vertex(r * cos(a), r * sin(a))
            a += 0.1
        end_shape()

    # Make a primitive (Rectangle)
    rectangle = create_geometry()
    with rectangle:
        no_fill()
        stroke(1.0)
        rect(-10, -10, 20, 20)


def draw():
    background(0.2)
    translate(mouse_x, mouse_y)
    # A white fill shows the geometries in their own colors
    fill(1.0)
    # Display the star and the path together
    draw_geometry(group)
    # The rectangle can be rotated on its own
    rotate(frame_count * 0.1)
    draw_geometry(rectangle)


run()
