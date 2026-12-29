# Blending
# by Andres Colubri.
#
# Images can be blended using one of the 10 blending modes.
# Click to go to cycle through the modes.
from processing_py import *


class Model:
    def __init__(self):
        self.img1 = load_image("data/layer1.jpg")
        self.img2 = load_image("data/layer2.jpg")
        self.sel_mode = REPLACE
        self.name = "REPLACE"


def setup():
    size(640, 360)
    no_stroke()
    return Model()


def draw(m):
    pic_alpha = remap(mouse_x, 0, width, 0, 1.0)

    background(0.0)

    tint(1.0, 1.0)
    image(m.img1, 0, 0)

    blend_mode(m.sel_mode)
    tint(1.0, pic_alpha)
    image(m.img2, 0, 0)

    blend_mode(REPLACE)
    fill(1.0)
    rect(0, 0, 94, 22)
    fill(0.0)
    text(m.name, 10, 15)


def mouse_pressed(m):
    if m.sel_mode == REPLACE:
        m.sel_mode = BLEND
        m.name = "BLEND"
    elif m.sel_mode == BLEND:
        m.sel_mode = ADD
        m.name = "ADD"
    elif m.sel_mode == ADD:
        m.sel_mode = SUBTRACT
        m.name = "SUBTRACT"
    elif m.sel_mode == SUBTRACT:
        m.sel_mode = LIGHTEST
        m.name = "LIGHTEST"
    elif m.sel_mode == LIGHTEST:
        m.sel_mode = DARKEST
        m.name = "DARKEST"
    elif m.sel_mode == DARKEST:
        m.sel_mode = DIFFERENCE
        m.name = "DIFFERENCE"
    elif m.sel_mode == DIFFERENCE:
        m.sel_mode = EXCLUSION
        m.name = "EXCLUSION"
    elif m.sel_mode == EXCLUSION:
        m.sel_mode = MULTIPLY
        m.name = "MULTIPLY"
    elif m.sel_mode == MULTIPLY:
        m.sel_mode = SCREEN
        m.name = "SCREEN"
    elif m.sel_mode == SCREEN:
        m.sel_mode = REPLACE
        m.name = "REPLACE"


run()
