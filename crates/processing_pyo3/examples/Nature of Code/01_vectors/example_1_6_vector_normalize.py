# Example 1.6: Vector Normalize
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Demonstration of normalizing a vector.
# Normalizing a vector sets its length to 1.
from processing_py import *


def setup():
    size(640, 360)


def draw():
    background(1.0)

    # A vector that points to the mouse position
    mouse = Vec2(mouse_x, mouse_y)
    # A vector that points to the center of the window
    center = Vec2(width / 2, height / 2)
    # Subtract center from mouse which results in a vector that points from center to mouse
    mouse -= center

    translate(width / 2, height / 2)
    stroke(0.78)
    stroke_weight(2)
    line(0, 0, mouse.x, mouse.y)

    # Normalize the vector
    mouse = mouse.normalized()

    # Multiply its length by 50
    mouse *= 50

    # Draw the resulting vector
    stroke(0.0)
    stroke_weight(8)
    line(0, 0, mouse.x, mouse.y)


run()
