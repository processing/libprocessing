"""An SVG drawn small, large and at its own size: the blue square covers the red one's outline each time, and the green square covers the large drawing."""
from processing_py import *

shape = None


def setup():
    global shape
    size(300, 300)
    shape = load_svg("shapes/two_rects.svg").geometry()


def draw():
    background(128)
    fill(255)
    stroke(0)

    push_matrix()
    translate(10, 10)
    scale(0.3)
    draw_geometry(shape)
    pop_matrix()

    push_matrix()
    translate(100, 10)
    scale(2)
    draw_geometry(shape)
    pop_matrix()

    fill(0, 255, 0)
    no_stroke()
    rect(100, 10, 50, 50)

    fill(255)
    stroke(0)
    draw_geometry(shape, 10, 150)


run()
