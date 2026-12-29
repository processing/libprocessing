# Button.
#
# Click on one of the colored shapes in the
# center of the image to change the color of
# the background.
from processing_py import *

rect_size = 90  # Diameter of rect
circle_size = 93  # Diameter of circle


class Model:
    def __init__(self):
        # Position of square button
        self.rect_x = width // 2 - rect_size - 10
        self.rect_y = height // 2 - rect_size // 2
        # Position of circle button
        self.circle_x = width // 2 + circle_size // 2 + 10
        self.circle_y = height // 2
        self.rect_color = color(0.0)
        self.rect_highlight = color(0.2)
        self.circle_color = color(1.0)
        self.circle_highlight = color(0.8)
        self.current_color = color(0.4)
        self.rect_over = False
        self.circle_over = False


def setup():
    size(640, 360)
    ellipse_mode(CENTER)
    return Model()


def draw(m):
    update(m)
    background(m.current_color)

    if m.rect_over:
        fill(m.rect_highlight)
    else:
        fill(m.rect_color)
    stroke(1.0)
    rect(m.rect_x, m.rect_y, rect_size, rect_size)

    if m.circle_over:
        fill(m.circle_highlight)
    else:
        fill(m.circle_color)
    stroke(0.0)
    ellipse(m.circle_x, m.circle_y, circle_size, circle_size)


def update(m):
    if over_circle(m.circle_x, m.circle_y, circle_size):
        m.circle_over = True
        m.rect_over = False
    elif over_rect(m.rect_x, m.rect_y, rect_size, rect_size):
        m.rect_over = True
        m.circle_over = False
    else:
        m.circle_over = m.rect_over = False


def mouse_pressed(m):
    if m.circle_over:
        m.current_color = m.circle_color
    if m.rect_over:
        m.current_color = m.rect_color


def over_rect(x, y, w, h):
    if x <= mouse_x <= x + w and y <= mouse_y <= y + h:
        return True
    else:
        return False


def over_circle(x, y, diameter):
    dis_x = x - mouse_x
    dis_y = y - mouse_y
    if sqrt(sq(dis_x) + sq(dis_y)) < diameter / 2:
        return True
    else:
        return False


run()
