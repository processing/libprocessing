# Example 8.7: Stochastic Tree
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Stochastic Tree
# Renders a simple tree-like structure via recursion
# Angles and number of branches are random
from processing_py import *


def setup():
    size(640, 360)
    frame_rate(1)


def draw():
    background(1.0)

    stroke(0.0)
    push()
    # Start the tree from the bottom of the screen
    translate(width / 2, height)
    stroke_weight(2)
    # Start the recursive branching!
    branch(100)
    pop()


def branch(length):
    # Draw the actual branch
    line(0, 0, 0, -length)
    # Move along to end
    translate(0, -length)

    # Each branch will be 2/3rds the size of the previous one
    length *= 0.67

    # All recursive functions must have an exit condition!!!!
    # Here, ours is when the length of the branch is 2 pixels or less
    if length > 2:
        # A random number of branches
        n = int(random(1, 4))
        for i in range(n):
            # Picking a random angle
            angle = random(-PI / 2, PI / 2)
            push()  # Save the current state of transformation (i.e. where are we now)
            rotate(angle)  # Rotate by theta
            branch(length)  # Ok, now call myself to branch again
            pop()  # Whenever we get back here, we "pop" in order to restore the previous matrix state


run()
