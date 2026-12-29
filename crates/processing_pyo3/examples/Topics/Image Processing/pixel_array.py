# Pixel Array.
#
# Click and drag the mouse up and down to control the signal and
# press and hold any key to see the current pixel being read.
# This program sequentially reads the color of every pixel of an image
# and displays this color to fill the window.
from processing_py import *


class Model:
    def __init__(self):
        self.img = load_image("data/sea.jpg")
        self.direction = 1
        self.signal = 0.0


def setup():
    size(640, 360)
    no_fill()
    stroke(1.0)
    frame_rate(30)
    m = Model()
    flush()  # make the image's pixels readable right away
    return m


def draw(m):
    if m.signal > m.img.width * m.img.height - 1 or m.signal < 0:
        m.direction = m.direction * -1

    if mouse_is_pressed:
        mx = constrain(mouse_x, 0, m.img.width - 1)
        my = constrain(mouse_y, 0, m.img.height - 1)
        m.signal = my * m.img.width + mx
    else:
        m.signal += 0.33 * m.direction

    sx = int(m.signal) % m.img.width
    sy = int(m.signal) // m.img.width

    if key_is_pressed:
        image(m.img, 0, 0)  # fast way to draw an image
        point(sx, sy)
        rect(sx - 5, sy - 5, 10, 10)
    else:
        c = m.img.get(sx, sy)
        background(c)


run()
