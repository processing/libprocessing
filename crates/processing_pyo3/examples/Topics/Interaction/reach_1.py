# Reach 1
# based on code from Keith Peters.
#
# The arm follows the position of the mouse by
# calculating the angles with atan2().
from processing_py import *

seg_length = 80


class Model:
    def __init__(self):
        self.x = width / 2
        self.y = height / 2
        self.x2 = self.x
        self.y2 = self.y


def setup():
    size(640, 360)
    stroke_weight(20.0)
    stroke(1.0, 0.39)
    return Model()


def draw(m):
    background(0.0)

    dx = mouse_x - m.x
    dy = mouse_y - m.y
    angle1 = atan2(dy, dx)

    tx = mouse_x - cos(angle1) * seg_length
    ty = mouse_y - sin(angle1) * seg_length
    dx = tx - m.x2
    dy = ty - m.y2
    angle2 = atan2(dy, dx)
    m.x = m.x2 + cos(angle2) * seg_length
    m.y = m.y2 + sin(angle2) * seg_length

    segment(m.x, m.y, angle1)
    segment(m.x2, m.y2, angle2)


def segment(x, y, a):
    push_matrix()
    translate(x, y)
    rotate(a)
    line(0, 0, seg_length, 0)
    pop_matrix()


run()
