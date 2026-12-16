"""An image made this frame blended over what was drawn before it: a white square with a red one inside."""
from processing_py import *


def setup():
    size(300, 300)


def draw():
    background(40)
    no_stroke()
    fill(255)
    rect(50, 50, 200, 200)
    source = create_image(100, 100)
    for y in range(100):
        for x in range(100):
            source.set(x, y, color(255, 0, 0))
    blend(source, BLEND, dst_rect=(100, 100, 100, 100))


run()
