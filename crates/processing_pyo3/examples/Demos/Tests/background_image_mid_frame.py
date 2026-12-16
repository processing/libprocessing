"""background(img) alone and after a drawn pass: both panels show only the image, a red-blue split."""
from processing_py import *

img = None
g = None


def setup():
    global img, g
    size(300, 160)
    img = create_image(2, 1)
    img.update_pixels([color(255, 0, 0), color(0, 0, 255)])
    g = create_graphics(60, 60)


def draw():
    background(40)
    g.begin_draw()
    g.background(img)
    g.end_draw()
    image(g, 20, 20, 120, 120)

    g.begin_draw()
    g.background(0, 255, 0)
    g.fill(255)
    g.rect(0, 0, 60, 60)
    g.background(img)
    g.end_draw()
    image(g, 160, 20, 120, 120)


run()
