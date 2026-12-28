# Example 1.8: Motion 101 Velocity And Constant Acceleration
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

mover = None


def setup():
    global mover
    size(640, 360)
    mover = Mover()


def draw():
    background(1.0)
    mover.show()
    mover.update()
    mover.check_edges()


class Mover:
    def __init__(self):
        self.position = Vec2(width / 2, height / 2)
        self.velocity = Vec2()
        self.acceleration = Vec2(-0.001, 0.01)
        self.top_speed = 10

    def update(self):
        self.velocity += self.acceleration
        self.velocity = self.velocity.limited(self.top_speed)
        self.position += self.velocity

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        circle(self.position.x, self.position.y, 48)

    def check_edges(self):
        if self.position.x > width:
            self.position.x = 0
        elif self.position.x < 0:
            self.position.x = width

        if self.position.y > height:
            self.position.y = 0
        elif self.position.y < 0:
            self.position.y = height


run()
