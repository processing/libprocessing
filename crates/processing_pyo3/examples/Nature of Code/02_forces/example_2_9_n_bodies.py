# Example 2.9: N Bodies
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

bodies = [None] * 10

G = 1


def setup():
    size(640, 360)
    for i in range(10):
        bodies[i] = Body(random(width), random(height), random(0.1, 2))


def draw():
    background(1.0)

    for i in range(len(bodies)):
        for j in range(len(bodies)):
            if i != j:
                force = bodies[j].attract(bodies[i])
                bodies[i].apply_force(force)

        bodies[i].update()
        bodies[i].show()


class Body:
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

    def attract(self, other):
        # Calculate direction of force
        force = self.position - other.position
        # Distance between objects
        distance = force.mag()
        # Limiting the distance to eliminate "extreme" results for very close or very far objects
        distance = constrain(distance, 5, 25)

        # Calculate gravitional force magnitude
        strength = (G * self.mass * other.mass) / (distance * distance)
        # Get force vector --> magnitude * direction
        force = force.with_mag(strength)
        return force


run()
