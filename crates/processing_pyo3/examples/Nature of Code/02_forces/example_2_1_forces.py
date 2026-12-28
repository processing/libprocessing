# Example 2.1: Forces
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
    print("Click mouse to apply wind force.")


def draw():
    background(1.0)

    gravity = Vec2(0, 0.1)
    mover.apply_force(gravity)

    if mouse_is_pressed:
        wind = Vec2(0.1, 0)
        mover.apply_force(wind)

    mover.update()
    mover.display()
    mover.check_edges()


class Mover:
    def __init__(self):
        self.mass = 1
        self.position = Vec2(width / 2, 30)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)

    def apply_force(self, force):
        f = force / self.mass
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration *= 0

    def display(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        ellipse(self.position.x, self.position.y, 48, 48)

    def check_edges(self):
        if self.position.x > width:
            self.position.x = width
            self.velocity.x *= -1
        elif self.position.x < 0:
            self.velocity.x *= -1
            self.position.x = 0
        if self.position.y > height:
            self.velocity.y *= -1
            self.position.y = height


run()
