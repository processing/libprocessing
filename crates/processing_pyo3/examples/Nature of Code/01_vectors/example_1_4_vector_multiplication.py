# Example 1.4: Vector Multiplication
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Example 1-4: Vector multiplication
from processing_py import *


def setup():
    size(640, 360)


def draw():
    background(1.0)

    mouse = Vec2(mouse_x, mouse_y)
    center = Vec2(width / 2, height / 2)
    mouse -= center

    translate(width / 2, height / 2)
    stroke_weight(2)
    stroke(0.78)
    line(0, 0, mouse.x, mouse.y)

    # Multiplying a vector!  The vector is now half its original size (multiplied by 0.5).
    mouse *= 0.5

    stroke(0.0)
    stroke_weight(4)
    line(0, 0, mouse.x, mouse.y)


run()
