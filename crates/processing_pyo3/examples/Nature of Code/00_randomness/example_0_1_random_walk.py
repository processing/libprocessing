# Example 0.1: Random Walk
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
        choice = floor(random(4))
        if choice == 0:
            self.x += 1
        elif choice == 1:
            self.x -= 1
        elif choice == 2:
            self.y += 1
        else:
            self.y -= 1


run()
