# Example 5.5: Create Path Object
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Path Following
# Path is a just a straight line in this example
# Via Reynolds: # http://www.red3d.com/cwr/steer/PathFollow.html
from processing_py import *

# A path object (series of connected points)
path = None


def setup():
    global path
    size(640, 360)
    path = Path()


def draw():
    background(1.0)
    path.show()


class Path:
    def __init__(self):
        # A path has a radius, how wide is it.
        # Picking some arbitrary values to initialize the path
        self.radius = 20
        self.start = Vec2(0, height / 3)
        # A path is only two points, start and end.
        self.end = Vec2(width, (2 * height) / 3)

    # Display the path.
    def show(self):
        stroke_weight(self.radius * 2)
        stroke(0.0, 0.39)
        line(self.start.x, self.start.y, self.end.x, self.end.y)
        stroke_weight(1)
        stroke(0.0)
        line(self.start.x, self.start.y, self.end.x, self.end.y)


run()
