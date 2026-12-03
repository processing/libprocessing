# Depth.
#
# Normally a shape is hidden by whatever is in front of it, in any drawing order.
# Left: the far box is hidden behind the near one. Middle: with depth_test(False)
# the far box is drawn over the near one. Right: the near box is drawn with
# depth_write(False), so the far box drawn after it covers it.
from processing_py import *


def setup():
    size(800, 400)
    mode_3d()


def near_box(x):
    push()
    translate(x, 0.0, 60.0)
    fill(240, 120, 40)
    box(120.0, 120.0, 20.0)
    pop()


def far_box(x):
    push()
    translate(x + 50.0, 30.0, -80.0)
    fill(60, 160, 240)
    box(140.0, 140.0, 20.0)
    pop()


def draw():
    camera_position(0.0, 0.0, 600.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(20, 30, 60)
    no_stroke()

    near_box(-260.0)
    far_box(-260.0)

    near_box(0.0)
    depth_test(False)
    far_box(0.0)
    depth_test(True)

    depth_write(False)
    near_box(260.0)
    depth_write(True)
    far_box(260.0)


run()
