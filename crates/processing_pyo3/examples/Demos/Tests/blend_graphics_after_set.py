"""A graphics edited with set() after its draw, then blended in: a white square with a red one in its corner."""
from processing_py import *

pg = None


def setup():
    global pg
    size(300, 300)
    pg = create_graphics(100, 100)


def draw():
    background(40)
    pg.begin_draw()
    pg.background(255)
    pg.end_draw()
    for y in range(50):
        for x in range(50):
            pg.set(x, y, color(255, 0, 0))
    blend(pg, BLEND, dst_rect=(50, 50, 200, 200))


run()
