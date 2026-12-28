# Example 3.9: The Wave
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

start_angle = 0
angle_velocity = 0.2


def setup():
    size(640, 360)


def draw():
    global start_angle
    background(1.0)

    angle = start_angle
    start_angle += 0.02

    for x in range(0, width + 1, 24):
        y = remap(sin(angle), -1, 1, 0, height)
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        circle(x, y, 48)
        angle += angle_velocity


run()
