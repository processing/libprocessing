# Example 2.4: Including Friction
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
    mover = Mover(width / 2, 30, 5)
    print("Click mouse to apply wind force.")


def draw():
    background(1.0)

    gravity = Vec2(0, 1)
    # I should scale by mass to be more accurate, but this example only has one circle
    mover.apply_force(gravity)

    if mouse_is_pressed:
        wind = Vec2(0.5, 0)
        mover.apply_force(wind)

    if mover.contact_edge():
        c = 0.1
        friction = mover.velocity.copy()
        friction *= -1
        friction = friction.with_mag(c)

        # Apply the friction force vector to the object.
        mover.apply_force(friction)

    mover.bounce_edges()
    mover.update()
    mover.show()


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

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        circle(self.position.x, self.position.y, self.radius * 2)

    def contact_edge(self):
        # The mover is touching the edge when it's within one pixel
        return self.position.y > height - self.radius - 1

    def bounce_edges(self):
        # A new variable to simulate an inelastic collision
        # 10% of the velocity's x or y component is lost
        bounce = -0.9
        if self.position.x > width - self.radius:
            self.position.x = width - self.radius
            self.velocity.x *= bounce
        elif self.position.x < self.radius:
            self.position.x = self.radius
            self.velocity.x *= bounce
        if self.position.y > height - self.radius:
            self.position.y = height - self.radius
            self.velocity.y *= bounce


run()
