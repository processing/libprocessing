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

# Variables for position and speed of ball.
x = 100
y = 100
xspeed = 2.5
yspeed = 2


def setup():
    size(640, 360)
    background(1.0)


def draw():
    global x, y, xspeed, yspeed
    background(1.0)

    # Move the ball according to its speed.
    x = x + xspeed
    y = y + yspeed

    # Check for bouncing.
    if x > width or x < 0:
        xspeed = xspeed * -1
    if y > height or y < 0:
        yspeed = yspeed * -1

    stroke(0.0)
    fill(0.5)
    stroke_weight(2)
    # Draw the ball at the position (x,y).
    circle(x, y, 48)


run()
