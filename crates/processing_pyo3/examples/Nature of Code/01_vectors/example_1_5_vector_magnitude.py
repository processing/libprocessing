# Example 1.5: Vector Magnitude
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Example 1-5: Vector magnitude
from processing_py import *


def setup():
    size(640, 360)


def draw():
    background(1.0)

    mouse = Vec2(mouse_x, mouse_y)
    center = Vec2(width / 2, height / 2)
    mouse -= center

    # The magnitude (i.e. length) of a vector can be accessed via the mag() function.  Here it is used as the width of a rectangle drawn at the top of the window.
    m = mouse.mag()
    fill(0.0)
    rect(10, 10, m, 10)

    translate(width / 2, height / 2)
    line(0, 0, mouse.x, mouse.y)


run()
