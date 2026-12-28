# Example 8.6: Recursive Tree
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Recursive Tree
# Renders a simple tree-like structure via recursion
# Branching angle calculated as a function of horizontal mouse position
from processing_py import *

angle = 0


def setup():
    size(640, 360)


def draw():
    global angle
    background(1.0)
    # Mapping the angle between 0 to 90° (HALF_PI) according to mouse_x
    angle = remap(mouse_x, 0, width, 0, HALF_PI)

    # Start the tree from the bottom of the canvas
    translate(width / 2, height)
    stroke(0.0)
    stroke_weight(2)
    branch(100)


# Each branch now receives its length as an argument.
def branch(len):
    line(0, 0, 0, -len)
    translate(0, -len)

    # Each branch's length shrinks by two-thirds.
    len *= 0.67

    if len > 2:
        push()
        rotate(angle)
        # Subsequent calls to branch() include the length argument.
        branch(len)
        pop()

        push()
        rotate(-angle)
        branch(len)
        pop()


run()
