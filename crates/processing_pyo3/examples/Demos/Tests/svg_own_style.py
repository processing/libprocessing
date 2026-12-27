"""An SVG keeps its own colors under the sketch's style: three red and blue pairs with outlines, then the same shapes in green with a thick black outline once its colors are cleared."""
from processing_py import *

styled = None
plain = None


def setup():
    global styled, plain
    size(440, 120)
    styled = load_svg("shapes/two_rects.svg").geometry()
    plain = load_svg("shapes/two_rects.svg").geometry()
    plain.clear_colors()


def draw():
    background(128)

    fill(0, 255, 0)
    stroke(255, 0, 255)
    draw_geometry(styled, 10, 10)

    no_fill()
    draw_geometry(styled, 120, 10)

    fill(255)
    no_stroke()
    draw_geometry(styled, 230, 10)

    fill(0, 255, 0)
    stroke(0)
    draw_geometry(plain, 340, 10)


run()
