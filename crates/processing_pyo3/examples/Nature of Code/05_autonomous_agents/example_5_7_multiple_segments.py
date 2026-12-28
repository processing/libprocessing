# Example 5.7: Multiple Segments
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
    path.add_point(-20, height / 2)
    path.add_point(100, 50)
    path.add_point(400, 200)
    path.add_point(width + 20, height / 2)


def draw():
    background(1.0)
    # Display the path
    path.show()


class Path:
    def __init__(self):
        self.radius = 20
        # create empty list that will store Vec2 objects
        self.points = []

    # This method allows us to add points to the path.
    def add_point(self, x, y):
        path_point = Vec2(x, y)
        self.points.append(path_point)

    def show(self):
        # Draw a thicker gray line for the path radius.
        stroke(0.78)
        stroke_weight(self.radius * 2)
        no_fill()
        begin_shape()
        for path_point in self.points:
            vertex(path_point.x, path_point.y)
        end_shape()

        # Draw a thin line for the path center.
        stroke(0.0)
        stroke_weight(1)
        begin_shape()
        for path_point in self.points:
            vertex(path_point.x, path_point.y)
        end_shape()


run()
