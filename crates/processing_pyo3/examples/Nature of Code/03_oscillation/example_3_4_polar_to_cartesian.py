# Example 3.4: Polar To Cartesian
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# PolarToCartesian
# Convert a polar coordinate (r,theta) to cartesian (x,y):
# x = r * cos(theta)
# y = r * sin(theta)
from processing_py import *

r = 0
theta = 0


def setup():
    global r, theta
    size(640, 360)
    # Initialize all values
    r = height * 0.35
    theta = 0


def draw():
    global theta
    background(1.0)

    # Translate the origin point to the center of the screen
    translate(width / 2, height / 2)

    # Convert polar to cartesian
    x = r * cos(theta)
    y = r * sin(theta)

    # Draw the ellipse at the cartesian coordinate
    fill(0.5)
    stroke(0.0)
    stroke_weight(2)
    line(0, 0, x, y)
    circle(x, y, 48)

    # Increase the angle over time
    theta += 0.02


run()
