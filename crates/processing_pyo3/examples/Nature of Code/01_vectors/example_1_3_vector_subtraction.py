# Example 1.3: Vector Subtraction
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Example 1-3: Vector subtraction
from processing_py import *


def setup():
    size(640, 360)


def draw():
    background(1.0)

    # Two vectors, one for the mouse position and one for the center of the window
    mouse = Vec2(mouse_x, mouse_y)
    center = Vec2(width / 2, height / 2)

    # Draw the original two vectors
    stroke_weight(4)
    stroke(0.78)
    line(0, 0, mouse.x, mouse.y)
    line(0, 0, center.x, center.y)

    # Vector subtraction!
    mouse -= center

    # Draw a line to represent the result of subtraction.
    # Notice how I move the origin with translate() to place the vector
    stroke(0.0)
    translate(width / 2, height / 2)
    line(0, 0, mouse.x, mouse.y)


run()
