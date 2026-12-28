"""Without the depth test a later fill covers an earlier outline: the green square hides part of the red one."""
from processing_py import *


def setup():
    size(400, 400)
    mode_3d()


def draw():
    background(0)
    depth_test(False)

    stroke(255, 0, 0)
    stroke_weight(10)
    fill(0, 0, 255)
    rect(-100, -100, 100, 100)

    no_stroke()
    fill(0, 255, 0)
    rect(-50, -50, 150, 150)


run()
