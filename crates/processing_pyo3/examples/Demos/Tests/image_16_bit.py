"""A 16-bit PNG, which loads as half floats: an orange square."""
from processing_py import *

img = None


def setup():
    global img
    size(160, 160)
    img = load_image("images/deep_16.png")


def draw():
    background(40)
    image(img, 20, 20, 120, 120)


run()
