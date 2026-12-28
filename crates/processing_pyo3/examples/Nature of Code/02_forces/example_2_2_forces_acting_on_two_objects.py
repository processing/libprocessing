# Example 2.2: Forces Acting On Two Objects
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

mover_a = None
mover_b = None


def setup():
    global mover_a, mover_b
    size(640, 360)
    # A large Mover on the left side of the window
    mover_a = Mover(200, 30, 10)
    # A smaller Mover on the right side of the window
    mover_b = Mover(440, 30, 2)
    print("Click mouse to apply wind force.")


def draw():
    background(1.0)

    gravity = Vec2(0, 0.1)
    mover_a.apply_force(gravity)
    mover_b.apply_force(gravity)

    if mouse_is_pressed:
        wind = Vec2(0.1, 0)
        mover_a.apply_force(wind)
        mover_b.apply_force(wind)

    mover_a.update()
    mover_a.show()
    mover_a.check_edges()

    mover_b.update()
    mover_b.show()
    mover_b.check_edges()


class Mover:
    def __init__(self, x, y, m):
        self.mass = m
        self.position = Vec2(x, y)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)

    def apply_force(self, force):
        f = force / self.mass
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration *= 0

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        circle(self.position.x, self.position.y, self.mass * 16)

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
