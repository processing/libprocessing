# Example 3.1: Angular Motion Using Rotate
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

# Position
angle = 0
# Velocity
angle_velocity = 0
# {!1} Acceleration
angle_acceleration = 0.0001


def setup():
    size(640, 360)


def draw():
    global angle, angle_velocity
    background(1.0)

    translate(width / 2, height / 2)
    rotate(angle)

    stroke(0.0)
    stroke_weight(2)
    fill(0.5)

    line(-60, 0, 60, 0)
    circle(60, 0, 16)
    circle(-60, 0, 16)

    # Angular equivalent of velocity += acceleration
    angle_velocity += angle_acceleration
    # Angular equivalent of position += velocity
    angle += angle_velocity


run()
