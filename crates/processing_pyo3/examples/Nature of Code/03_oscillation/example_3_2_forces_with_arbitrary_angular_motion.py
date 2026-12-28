# Example 3.2: Forces With Arbitrary Angular Motion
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

movers = [None] * 20
attractor = None


def setup():
    global attractor
    size(640, 360)

    for i in range(20):
        movers[i] = Mover(random(width), random(height), random(0.1, 2))
    attractor = Attractor()


def draw():
    background(1.0)

    attractor.display()

    for i in range(len(movers)):
        force = attractor.attract(movers[i])
        movers[i].apply_force(force)

        movers[i].update()
        movers[i].show()


class Attractor:
    def __init__(self):
        self.position = Vec2(width / 2, height / 2)
        self.mass = 20
        self.G = 1

    def attract(self, mover):
        # Calculate direction of force
        force = self.position - mover.position
        # Distance between objects
        distance = force.mag()
        # Limiting the distance to eliminate "extreme" results for very close or very far objects
        distance = constrain(distance, 5, 25)

        # Calculate gravitional force magnitude
        strength = (self.G * self.mass * mover.mass) / (distance * distance)
        # Get force vector --> magnitude * direction
        force = force.with_mag(strength)
        return force

    # Method to display
    def display(self):
        ellipse_mode(CENTER)
        stroke(0.0)
        fill(0.69, 0.78)
        circle(self.position.x, self.position.y, self.mass * 2)


class Mover:
    def __init__(self, x, y, mass):
        self.mass = mass
        self.radius = self.mass * 8
        self.position = Vec2(x, y)
        self.angle = 0
        self.angle_velocity = 0
        self.angle_acceleration = 0
        self.velocity = Vec2(random(-1, 1), random(-1, 1))
        self.acceleration = Vec2(0, 0)

    def apply_force(self, force):
        f = force / self.mass
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.angle_acceleration = self.acceleration.x / 10.0
        self.angle_velocity += self.angle_acceleration
        self.angle_velocity = constrain(self.angle_velocity, -0.1, 0.1)
        self.angle += self.angle_velocity
        self.acceleration *= 0

    def show(self):
        stroke_weight(2)
        stroke(0.0)
        fill(0.5, 0.5)
        rect_mode(CENTER)
        push()
        translate(self.position.x, self.position.y)
        rotate(self.angle)
        circle(0, 0, self.radius * 2)
        line(0, 0, self.radius, 0)
        pop()


run()
