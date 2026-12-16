"""Two graphics whose style textures with each other's output, both edited by set: two white squares."""
from processing_py import *

a = None
b = None


def white_square(g):
    for y in range(15, 25):
        for x in range(15, 25):
            g.set(x, y, color(255))


def setup():
    global a, b
    size(300, 160)
    a = create_graphics(40, 40)
    b = create_graphics(40, 40)


def draw():
    background(40)

    a.begin_draw()
    a.background(255, 0, 0)
    a.texture(b)
    a.end_draw()

    b.begin_draw()
    b.background(0, 0, 255)
    b.texture(a)
    b.end_draw()

    white_square(a)
    white_square(b)

    image(a, 20, 20, 120, 120)
    image(b, 160, 20, 120, 120)


run()
