# Example 3.6: Simple Harmonic Motion II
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
angle_velocity = 0.05


def setup():
    size(640, 360)


def draw():
    global angle
    background(1.0)

    amplitude = 200
    x = amplitude * sin(angle)
    angle += angle_velocity

    translate(width / 2, height / 2)

    stroke(0.0)
    stroke_weight(2)
    fill(0.5)
    line(0, 0, x, 0)
    circle(x, 0, 48)


run()
