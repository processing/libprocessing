# Example 2.3: Gravity Scaled By Mass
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

    gravity_a = gravity * mover_a.mass
    mover_a.apply_force(gravity_a)

    gravity_b = gravity * mover_b.mass
    mover_b.apply_force(gravity_b)

    if mouse_is_pressed:
        wind = Vec2(0.1, 0)
        mover_a.apply_force(wind)
        mover_b.apply_force(wind)

    mover_a.update()
    mover_a.display()
    mover_a.check_edges()

    mover_b.update()
    mover_b.display()
    mover_b.check_edges()


class Mover:
    def __init__(self, x, y, m):
        self.mass = m
        self.radius = m * 8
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

    def display(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        circle(self.position.x, self.position.y, self.radius * 2)

    def check_edges(self):
        if self.position.x > width - self.radius:
            self.position.x = width - self.radius
            self.velocity.x *= -1
        elif self.position.x < self.radius:
            self.position.x = self.radius
            self.velocity.x *= -1
        if self.position.y > height - self.radius:
            self.position.y = height - self.radius
            self.velocity.y *= -1


run()
