# Moving On Curves.
#
# In this example, the circles moves along the curve y = x^4.
# Click the mouse to have it move to a new position.
from processing_py import *

exponent = 4  # Determines the curve
step = 0.01  # Size of each step along the path


class Model:
    def __init__(self):
        self.begin_x = 20.0  # Initial x-coordinate
        self.begin_y = 10.0  # Initial y-coordinate
        self.end_x = 570.0  # Final x-coordinate
        self.end_y = 320.0  # Final y-coordinate
        self.dist_x = self.end_x - self.begin_x  # X-axis distance to move
        self.dist_y = self.end_y - self.begin_y  # Y-axis distance to move
        self.x = 0.0  # Current x-coordinate
        self.y = 0.0  # Current y-coordinate
        self.pct = 0.0  # Percentage traveled (0.0 to 1.0)


def setup():
    size(640, 360)
    no_stroke()
    return Model()


def draw(m):
    fill(0.0, 0.01)
    rect(0, 0, width, height)
    m.pct += step
    if m.pct < 1.0:
        m.x = m.begin_x + (m.pct * m.dist_x)
        m.y = m.begin_y + (pow(m.pct, exponent) * m.dist_y)
    fill(1.0)
    ellipse(m.x, m.y, 20, 20)


def mouse_pressed(m):
    m.pct = 0.0
    m.begin_x = m.x
    m.begin_y = m.y
    m.end_x = mouse_x
    m.end_y = mouse_y
    m.dist_x = m.end_x - m.begin_x
    m.dist_y = m.end_y - m.begin_y


run()
