# Example 3.8: Static Wave
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

from processing_py import *

angle = 0
angle_velocity = 0.2
amplitude = 100


def setup():
    global angle
    size(640, 360)
    background(1.0)

    stroke(0.0)
    stroke_weight(2)
    fill(0.5, 0.5)

    for x in range(0, width + 1, 24):
        # 1) Calculate the y position according to amplitude and sine of the angle.
        y = amplitude * sin(angle)
        # 2) Draw a circle at the (x,y) position.
        circle(x, y + height / 2, 48)
        # 3) Increment the angle according to angular velocity.
        angle += angle_velocity


run()
