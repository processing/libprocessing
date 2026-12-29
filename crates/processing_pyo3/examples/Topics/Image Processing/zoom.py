# Zoom.
#
# Move the cursor over the image to alter its position. Click and press
# the mouse to zoom. This program displays a series of lines with their
# heights corresponding to a color value read from an image.
from processing_py import *

res = 5


class Model:
    def __init__(self):
        self.sval = 1.0
        self.nmx = 0.0
        self.nmy = 0.0
        self.img = load_image("data/ystone08.jpg")
        flush()  # make the image's pixels readable right away
        self.img_pixels = []
        for j in range(self.img.width):
            self.img_pixels.append([0] * self.img.height)
        for i in range(self.img.height):
            for j in range(self.img.width):
                self.img_pixels[j][i] = self.img.get(j, i)


def setup():
    size(640, 360)
    mode_3d()
    no_fill()
    stroke(1.0)
    return Model()


def draw(m):
    background(0.0)

    m.nmx += (mouse_x - m.nmx) / 20
    m.nmy += (mouse_y - m.nmy) / 20

    if mouse_is_pressed:
        m.sval += 0.005
    else:
        m.sval -= 0.01

    m.sval = constrain(m.sval, 1.0, 2.0)

    translate(m.nmx * m.sval - 100, m.nmy * m.sval - 100, -50)
    scale(m.sval)
    rotate_z(PI / 9 - m.sval + 1.0)
    rotate_x(PI / m.sval / 8 - 0.125)
    rotate_y(m.sval / 8 - 0.125)

    translate(-width / 2, -height / 2, 0)

    for i in range(0, m.img.height, res):
        for j in range(0, m.img.width, res):
            rr = m.img_pixels[j][i].r
            gg = m.img_pixels[j][i].g
            bb = m.img_pixels[j][i].b
            tt = (rr + gg + bb) * 255
            stroke(rr, gg, gg)
            line(i, j, tt / 10 - 20, i, j, tt / 10)


run()
