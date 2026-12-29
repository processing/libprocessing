# Example 1.1: Bouncing Ball No Vectors
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Example 1-1: Bouncing Ball, no vectors
from processing_py import *


class Model:
    def __init__(self):
        # Variables for position and speed of ball.
        self.x = 100
        self.y = 100
        self.xspeed = 2.5
        self.yspeed = 2


def setup():
    size(640, 360)
    background(1.0)
    return Model()


def draw(m):
    background(1.0)

    # Move the ball according to its speed.
    m.x = m.x + m.xspeed
    m.y = m.y + m.yspeed

    # Check for bouncing.
    if m.x > width or m.x < 0:
        m.xspeed = m.xspeed * -1
    if m.y > height or m.y < 0:
        m.yspeed = m.yspeed * -1

    stroke(0.0)
    fill(0.5)
    stroke_weight(2)
    # Draw the ball at the position (x,y).
    circle(m.x, m.y, 48)


run()
