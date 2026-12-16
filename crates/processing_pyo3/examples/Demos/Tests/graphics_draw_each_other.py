"""Two graphics drawing each other while both record: renders without hanging."""
from processing_py import *

a = None
b = None


def setup():
    global a, b
    size(300, 160)
    a = create_graphics(60, 60)
    b = create_graphics(60, 60)


def draw():
    background(40)
    a.begin_draw()
    b.begin_draw()
    a.background(255, 0, 0)
    b.background(0, 0, 255)
    a.image(b, 30, 30, 30, 30)
    b.image(a, 30, 30, 30, 30)
    a.end_draw()
    b.end_draw()
    image(a, 20, 20, 120, 120)
    image(b, 160, 20, 120, 120)


run()
