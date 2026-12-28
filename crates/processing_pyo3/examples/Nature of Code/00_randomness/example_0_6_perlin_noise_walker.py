# Example 0.6: Perlin Noise Walker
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
    size(640, 360)  # creating canvas of size 640 x 240
    walker = Walker()  # creating an instance/object of class Walker
    background(1.0)


def draw():
    walker.step()
    walker.show()


class Walker:
    def __init__(self):
        self.tx = 0
        self.ty = 10000

    def step(self):
        # x- and y-position mapped from noise
        self.x = remap(noise(self.tx), 0, 1, 0, width)
        self.y = remap(noise(self.ty), 0, 1, 0, height)

        # Move forward through time.
        self.tx += 0.01
        self.ty += 0.01

    def show(self):
        stroke_weight(2)
        fill(0.5)
        stroke(0.0)
        circle(self.x, self.y, 48)


run()
