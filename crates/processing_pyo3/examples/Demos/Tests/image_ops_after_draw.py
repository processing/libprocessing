"""An image filtered and an image copied into between draws: red then cyan, blue then green."""
from processing_py import *

filtered = None
copied = None
green = None


def setup():
    global filtered, copied, green
    size(300, 300)
    filtered = create_image(16, 16)
    copied = create_image(16, 16)
    green = create_image(16, 16)
    green.update_pixels([color(0, 255, 0)] * (16 * 16))


def draw():
    background(40)
    no_stroke()

    filtered.update_pixels([color(255, 0, 0)] * (16 * 16))
    image(filtered, 20, 20, 120, 120)
    filtered.filter(INVERT)
    image(filtered, 160, 20, 120, 120)

    copied.update_pixels([color(0, 0, 255)] * (16 * 16))
    image(copied, 20, 160, 120, 120)
    copied.copy_from(green)
    image(copied, 160, 160, 120, 120)


run()
