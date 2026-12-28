# Example 8.1: Recursive Circles Once
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Simple Recursion
from processing_py import *


def setup():
    size(640, 360)


def draw():
    background(1.0)
    draw_circles(width / 2, height / 2, width / 2)
    no_loop()


# Very simple function that draws one circle
# and recursively calls itself
def draw_circles(x, y, r):
    stroke(0.0)
    stroke_weight(2)
    circle(x, y, r * 2)
    # Exit condition, stop when radius is too small
    if r > 4:
        r *= 0.75
        # Call the function inside the function! (recursion!)
        draw_circles(x, y, r)


run()
