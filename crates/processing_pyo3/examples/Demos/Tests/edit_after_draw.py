"""Each row draws, changes and redraws something: the left square stays red, the right is blue."""
from processing_py import *

img = None
mat = None
g = None


def fill_image(c):
    img.update_pixels([c] * (img.width * img.height))


def setup():
    global img, mat, g
    size(300, 300)
    img = create_image(16, 16)
    mat = Material.pbr()
    mat.unlit()
    g = create_graphics(32, 32)


def draw():
    background(40)
    no_stroke()

    fill_image(color(255, 0, 0))
    image(img, 40, 20, 80, 80)
    fill_image(color(0, 0, 255))
    image(img, 180, 20, 80, 80)

    g.begin_draw()
    g.background(255, 0, 0)
    g.end_draw()
    image(g, 40, 110, 80, 80)
    g.begin_draw()
    g.background(0, 0, 255)
    g.end_draw()
    image(g, 180, 110, 80, 80)

    mat.set(base_color=[1.0, 0.0, 0.0, 1.0])
    material(mat)
    rect(40, 200, 80, 80)
    mat.set(base_color=[0.0, 0.0, 1.0, 1.0])
    rect(180, 200, 80, 80)


run()
