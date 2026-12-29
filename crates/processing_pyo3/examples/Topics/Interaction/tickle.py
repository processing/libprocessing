# Tickle.
#
# The word "tickle" jitters when the cursor hovers over.
# Sometimes, it can be tickled off the screen.
from processing_py import *

message = "tickle"


class Model:
    def __init__(self):
        # horizontal and vertical radius of the text
        self.hr = text_width(message) / 2
        self.vr = (text_ascent() + text_descent()) / 2
        # X and Y coordinates of text
        self.x = width / 2
        self.y = height / 2


def setup():
    size(640, 360)

    # Create the font
    text_font(load_font("data/SourceCodePro-Regular.ttf"))
    text_size(36)
    text_align(CENTER, CENTER)
    no_stroke()
    return Model()


def draw(m):
    # Instead of clearing the background, fade it by drawing
    # a semi-transparent rectangle on top
    fill(0.8, 0.47)
    rect(0, 0, width, height)

    # If the cursor is over the text, change the position
    if abs(mouse_x - m.x) < m.hr and abs(mouse_y - m.y) < m.vr:
        m.x += random(-5, 5)
        m.y += random(-5, 5)
    fill(0.0)
    text("tickle", m.x, m.y)


run()
