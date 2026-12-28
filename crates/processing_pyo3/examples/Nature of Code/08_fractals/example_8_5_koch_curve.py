# Example 8.5: Koch Curve
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Koch Curve
# Renders a simple fractal, the Koch snowflake
# Each recursive level drawn in sequence
from processing_py import *

# An array for all the line segments
segments = []


def setup():
    size(640, 360)
    # Left side of canvas
    start = Vec2(0, 300)
    # Right side of canvas
    end = Vec2(width, 300)

    # The first KochLine object
    segments.append(KochLine(start, end))

    # Apply the Koch rules five times.
    for i in range(5):
        generate()


def draw():
    background(1.0)
    for segment in segments:
        segment.show()
    no_loop()


def generate():
    global segments
    # Create the next array
    next = []
    # For every segment
    for segment in segments:
        # Calculate 5 koch Vec2s (done for us by the line object)
        a, b, c, d, e = segment.koch_points()
        # Make line segments between all the vectors and add them
        next.append(KochLine(a, b))
        next.append(KochLine(b, c))
        next.append(KochLine(c, d))
        next.append(KochLine(d, e))
    # The next segments!
    segments = next


# Koch Curve
# A class to describe one line segment in the fractal
# Includes methods to calculate mid Vec2s along the line according to the Koch algorithm
class KochLine:
    # Two Vec2s,
    # start is the "left" Vec2 and
    # end is the "right" Vec2
    def __init__(self, a, b):
        self.start = a.copy()
        self.end = b.copy()

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        line(self.start.x, self.start.y, self.end.x, self.end.y)

    def koch_points(self):
        # Just the first point!
        a = self.start.copy()
        # Just the last point!
        e = self.end.copy()

        # A vector pointing in the direction, 1/3rd the length
        v = self.end - self.start
        v *= 1 / 3

        # b is just 1/3 of the way
        b = a + v
        # d is just another 1/3 of the way
        d = b + v

        # Rotate by -PI/3 radians (negative angle so it rotates "up").
        v = v.rotated(-PI / 3)
        # Move along
        c = b + v

        # Return all five points in a list
        return [a, b, c, d, e]


run()
