"""Pixels set and a filter applied after end_draw: a white square on red, a white square on magenta, and plain magenta."""
from processing_py import *

plain = None
filtered = None
inverted = None


def white_square(g):
    for y in range(15, 25):
        for x in range(15, 25):
            g.set(x, y, color(255))


def setup():
    global plain, filtered, inverted
    size(440, 160)
    plain = create_graphics(40, 40)
    filtered = create_graphics(40, 40)
    inverted = create_graphics(40, 40)


def draw():
    background(40)

    plain.begin_draw()
    plain.background(255, 0, 0)
    plain.end_draw()
    white_square(plain)

    filtered.begin_draw()
    filtered.background(0, 255, 0)
    filtered.filter(INVERT)
    filtered.end_draw()
    white_square(filtered)

    inverted.begin_draw()
    inverted.background(0, 255, 0)
    inverted.end_draw()
    inverted.filter(INVERT)

    image(plain, 20, 20, 120, 120)
    image(filtered, 160, 20, 120, 120)
    image(inverted, 300, 20, 120, 120)


run()
