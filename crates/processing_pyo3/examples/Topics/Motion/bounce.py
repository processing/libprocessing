# Bounce.
#
# When the shape hits the edge of the window, it reverses its direction.
from processing_py import *

rad = 60  # Width of the shape

xspeed = 2.8  # Speed of the shape
yspeed = 2.2  # Speed of the shape


class Model:
    def __init__(self):
        # Set the starting position of the shape
        self.xpos = width / 2
        self.ypos = height / 2

        self.xdirection = 1  # Left or Right
        self.ydirection = 1  # Top to Bottom


def setup():
    size(640, 360)
    no_stroke()
    frame_rate(30)
    ellipse_mode(RADIUS)
    return Model()


def draw(m):
    background(0.4)

    # Update the position of the shape
    m.xpos = m.xpos + (xspeed * m.xdirection)
    m.ypos = m.ypos + (yspeed * m.ydirection)

    # Test to see if the shape exceeds the boundaries of the screen
    # If it does, reverse its direction by multiplying by -1
    if m.xpos > width - rad or m.xpos < rad:
        m.xdirection *= -1
    if m.ypos > height - rad or m.ypos < rad:
        m.ydirection *= -1

    # Draw the shape
    ellipse(m.xpos, m.ypos, rad, rad)


run()
