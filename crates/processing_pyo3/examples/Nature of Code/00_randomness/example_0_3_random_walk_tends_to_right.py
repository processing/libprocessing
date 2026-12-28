# Example 0.3: Random Walk Tends To Right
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

walker = None


def setup():
    global walker
    size(640, 360)
    # Creating the Walker object!
    walker = Walker()
    background(1.0)


def draw():
    walker.step()
    walker.show()


class Walker:
    def __init__(self):
        self.x = width / 2
        self.y = height / 2

    def show(self):
        stroke(0.0)
        point(self.x, self.y)

    def step(self):
        r = random(1)
        # A 40% of moving to the right!
        if r < 0.4:
            self.x += 1
        elif r < 0.6:
            self.x -= 1
        elif r < 0.8:
            self.y += 1
        else:
            self.y -= 1
        self.x = constrain(self.x, 0, width - 1)
        self.y = constrain(self.y, 0, height - 1)


run()
