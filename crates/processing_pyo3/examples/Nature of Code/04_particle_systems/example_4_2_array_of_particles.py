# Example 4.2: Array of Particles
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

particles = []


def setup():
    size(640, 360)


def draw():
    background(1.0)
    particles.append(Particle(width / 2, 20))

    # Looping through backwards to delete
    for i in range(len(particles) - 1, -1, -1):
        particle = particles[i]
        particle.run()
        if particle.is_dead():
            # remove the particle
            particles.pop(i)


# Simple Particle System


# A simple Particle class
class Particle:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        self.velocity = Vec2(random(-1, 1), random(-2, 0))
        self.acceleration = Vec2(0, 0)
        self.lifespan = 255.0

    def run(self):
        gravity = Vec2(0, 0.05)
        self.apply_force(gravity)
        self.update()
        self.show()

    def apply_force(self, force):
        self.acceleration += force

    # Method to update position
    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.lifespan -= 2
        self.acceleration *= 0

    # Method to display
    def show(self):
        stroke(0.0, self.lifespan / 255)
        stroke_weight(2)
        fill(0.5, self.lifespan / 255)
        circle(self.position.x, self.position.y, 8)

    # Is the particle still useful?
    def is_dead(self):
        return self.lifespan < 0.0


run()
