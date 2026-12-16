"""Graphics edited by set and read by another before they present: the left pair shows a white square on blue twice, the right pair shows red, then a white square on blue."""
from processing_py import *

a = None
b = None
c = None
d = None


def setup():
    global a, b, c, d
    size(600, 160)
    a = create_graphics(40, 40)
    b = create_graphics(40, 40)
    c = create_graphics(40, 40)
    d = create_graphics(40, 40)


def draw():
    background(40)

    a.begin_draw()
    a.background(0, 0, 255)
    a.end_draw()

    a.begin_draw()
    for y in range(15, 25):
        for x in range(15, 25):
            a.set(x, y, color(255))
    b.begin_draw()
    b.background(0)
    b.image(a, 0, 0)
    a.end_draw()
    b.end_draw()

    c.begin_draw()
    c.background(0, 0, 255)
    c.end_draw()

    c.begin_draw()
    for y in range(15, 25):
        for x in range(15, 25):
            c.set(x, y, color(255))
    d.begin_draw()
    d.background(0)
    d.image(c, 0, 0)
    c.background(255, 0, 0)
    c.end_draw()
    d.end_draw()

    image(a, 20, 20, 120, 120)
    image(b, 160, 20, 120, 120)
    image(c, 320, 20, 120, 120)
    image(d, 460, 20, 120, 120)


run()
