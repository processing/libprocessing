# Example 8.3: Recursive Circles Four Times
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
    draw_circles(width / 2, height / 2, 320)
    no_loop()


def draw_circles(x, y, radius):
    stroke(0.0)
    no_fill()
    circle(x, y, radius * 2)
    if radius > 16:
        # draw_circles() calls itself four times.
        draw_circles(x + radius / 2, y, radius / 2)
        draw_circles(x - radius / 2, y, radius / 2)
        draw_circles(x, y + radius / 2, radius / 2)
        draw_circles(x, y - radius / 2, radius / 2)


run()
