"""A graphics drawn and dropped in the same frame: a red square with a white circle."""
import gc

from processing_py import *


def setup():
    size(160, 160)


def draw():
    background(40)
    g = create_graphics(60, 60)
    g.begin_draw()
    g.background(255, 0, 0)
    g.no_stroke()
    g.fill(255)
    g.circle(30, 30, 30)
    g.end_draw()
    image(g, 20, 20, 120, 120)
    del g
    gc.collect()


run()
