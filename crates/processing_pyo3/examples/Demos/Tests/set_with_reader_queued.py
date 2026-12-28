"""Pixels set on a graphics after another canvas queued a read of it: the left square has a red corner, the right one adds a blue corner and a white square."""
from processing_py import *

g = None


def setup():
    global g
    size(320, 160)
    g = create_graphics(40, 40)


def draw():
    background(40)

    g.begin_draw()
    g.background(0)
    g.end_draw()

    g.begin_draw()
    g.load_pixels()
    for y in range(10):
        for x in range(10):
            g.set(x, y, color(255, 0, 0))
    image(g, 20, 20, 120, 120)
    for y in range(30, 40):
        for x in range(30, 40):
            g.set(x, y, color(0, 0, 255))
    g.no_stroke()
    g.rect(15, 15, 10, 10)
    g.end_draw()

    image(g, 180, 20, 120, 120)


run()
