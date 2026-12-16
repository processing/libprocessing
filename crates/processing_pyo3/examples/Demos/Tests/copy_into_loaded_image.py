"""A red image copied into a loaded image, and the logo copied into itself: the logo, then red."""
from processing_py import *

logo = None
target = None
red = None


def setup():
    global logo, target, red
    size(400, 200)
    logo = load_image("images/logo.png")
    target = load_image("images/logo.png", "png")
    red = create_image(64, 64)
    for y in range(64):
        for x in range(64):
            red.set(x, y, color(255, 0, 0))


def draw():
    background(40)
    logo.copy_from(logo)
    target.copy_from(red)
    image(logo, 10, 10, 180, 180)
    image(target, 210, 10, 180, 180)


run()
