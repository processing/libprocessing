# Example 1.2: Bouncing Ball Vectors
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Example 1-2: Bouncing Ball, with Vec2!
from processing_py import *

# Instead of a bunch of floats, we now just have two variables.
position = None
velocity = None


def setup():
    global position, velocity
    size(640, 360)
    # Note how Vec2() has to be called inside of setup().
    position = Vec2(100, 100)
    velocity = Vec2(2.5, 2)


def draw():
    global position
    background(1.0)
    position += velocity

    # We still sometimes need to refer to the individual components of a Vec2 and can do so using the dot syntax: position.x, velocity.y, etc.
    if position.x > width or position.x < 0:
        velocity.x = velocity.x * -1
    if position.y > height or position.y < 0:
        velocity.y = velocity.y * -1

    stroke(0.0)
    fill(0.5)
    stroke_weight(2)
    circle(position.x, position.y, 48)


run()
