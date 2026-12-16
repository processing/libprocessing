"""One image file loaded twice, each image's pixels replaced in turn between draws of the first: the logo, the logo, then blue."""
from processing_py import *

first = None
second = None
original = None


def fill_pixels(target, c):
    for y in range(target.height):
        for x in range(target.width):
            target.set(x, y, c)


def setup():
    global first, second, original
    size(600, 200)
    first = load_image("images/logo.png")
    second = load_image("images/logo.png")
    original = first.load_pixels()


def draw():
    background(40)
    first.update_pixels(original)
    image(first, 10, 10, 180, 180)
    fill_pixels(second, color(255, 0, 0))
    image(first, 210, 10, 180, 180)
    fill_pixels(first, color(0, 0, 255))
    image(first, 410, 10, 180, 180)


run()
