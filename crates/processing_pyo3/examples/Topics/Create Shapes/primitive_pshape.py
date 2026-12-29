# PrimitivePShape
#
# Using a retained geometry to display a primitive shape (in this case, ellipse).
from processing_py import *

# The retained geometries
circle = None
outline = None


def setup():
    global circle, outline
    size(640, 360)
    # Everything drawn inside a "with" block is stored in the geometry
    circle = create_geometry()
    with circle:
        no_stroke()
        fill(1.0)
        ellipse(0, 0, 100, 50)

    # The outline is a geometry of its own, so it can keep its color
    outline = create_geometry()
    with outline:
        no_fill()
        stroke(1.0)
        stroke_weight(4)
        ellipse(0, 0, 100, 50)


def draw():
    background(0.2)
    # We can use translate to move the geometry
    translate(mouse_x, mouse_y)
    # The fill is multiplied with the colors stored in a geometry,
    # so the white ellipse takes on whatever fill we set here
    fill(remap(mouse_x, 0, width, 0, 1))
    draw_geometry(circle)
    # A white fill leaves the outline white
    fill(1.0)
    draw_geometry(outline)


run()
