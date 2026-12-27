"""One gray value in each hue color mode: three mid gray squares, then three white ones."""
from processing_py import *


def setup():
    size(340, 220)


def draw():
    color_mode(RGB, 255)
    background(0, 60, 120)
    no_stroke()
    for i, mode in enumerate((HSB, HSL, HWB)):
        color_mode(mode, 100)
        fill(50)
        rect(20 + i * 110, 20, 80, 80)
        fill(100)
        rect(20 + i * 110, 120, 80, 80)


run()
