# Mouse Functions.
#
# Click on the box and drag it across the screen.
from processing_py import *

box_size = 75


class Model:
    def __init__(self):
        self.bx = width / 2.0
        self.by = height / 2.0
        self.over_box = False
        self.locked = False
        self.x_offset = 0.0
        self.y_offset = 0.0


def setup():
    size(640, 360)
    rect_mode(RADIUS)
    return Model()


def draw(m):
    background(0.0)

    # Test if the cursor is over the box
    if (mouse_x > m.bx - box_size and mouse_x < m.bx + box_size and
            mouse_y > m.by - box_size and mouse_y < m.by + box_size):
        m.over_box = True
        if not m.locked:
            stroke(1.0)
            fill(0.6)
    else:
        stroke(0.6)
        fill(0.6)
        m.over_box = False

    # Draw the box
    rect(m.bx, m.by, box_size, box_size)


def mouse_pressed(m):
    if m.over_box:
        m.locked = True
        fill(1.0, 1.0, 1.0)
    else:
        m.locked = False
    m.x_offset = mouse_x - m.bx
    m.y_offset = mouse_y - m.by


def mouse_dragged(m):
    if m.locked:
        m.bx = mouse_x - m.x_offset
        m.by = mouse_y - m.y_offset


def mouse_released(m):
    m.locked = False


run()
