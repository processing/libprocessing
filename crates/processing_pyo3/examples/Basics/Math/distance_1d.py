# Distance 1D.
#
# Move the mouse left and right to control the
# speed and direction of the moving shapes.
from processing_py import *

thin = 8
thick = 36


class Model:
    def __init__(self):
        self.xpos1 = width / 2
        self.xpos2 = width / 2
        self.xpos3 = width / 2
        self.xpos4 = width / 2


def setup():
    size(640, 360)
    no_stroke()
    return Model()


def draw(m):
    background(0.0)

    mx = mouse_x * 0.4 - width / 5.0

    fill(0.4)
    rect(m.xpos2, 0, thick, height / 2)
    fill(0.8)
    rect(m.xpos1, 0, thin, height / 2)
    fill(0.4)
    rect(m.xpos4, height / 2, thick, height / 2)
    fill(0.8)
    rect(m.xpos3, height / 2, thin, height / 2)

    m.xpos1 += mx / 16
    m.xpos2 += mx / 64
    m.xpos3 -= mx / 16
    m.xpos4 -= mx / 64

    if m.xpos1 < -thin:
        m.xpos1 = width
    if m.xpos1 > width:
        m.xpos1 = -thin
    if m.xpos2 < -thick:
        m.xpos2 = width
    if m.xpos2 > width:
        m.xpos2 = -thick
    if m.xpos3 < -thin:
        m.xpos3 = width
    if m.xpos3 > width:
        m.xpos3 = -thin
    if m.xpos4 < -thick:
        m.xpos4 = width
    if m.xpos4 > width:
        m.xpos4 = -thick


run()
