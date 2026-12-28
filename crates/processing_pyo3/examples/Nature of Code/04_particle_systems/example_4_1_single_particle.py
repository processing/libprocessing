# Example 4.1: Single Particle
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

particle = None


def setup():
    global particle
    size(640, 360)
    particle = Particle(width / 2, 10)


def draw():
    global particle
    background(1.0)
    # Operating the single Particle
    particle.update()
    particle.show()

    # Applying a gravity force
    gravity = Vec2(0, 0.1)
    particle.apply_force(gravity)

    # Checking the particle's state and making a new particle
    if particle.is_dead():
        particle = Particle(width / 2, 20)
        print("Particle dead!")


# Simple Particle System


# A simple Particle class
class Particle:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        # For demonstration purposes the Particle has a random velocity.
        self.velocity = Vec2(random(-1, 1), random(-2, 0))
        self.acceleration = Vec2(0, 0)
        self.lifespan = 255.0

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.lifespan -= 2.0
        self.acceleration *= 0

    def show(self):
        stroke(0.0, self.lifespan / 255)
        fill(0.0, self.lifespan / 255)
        circle(self.position.x, self.position.y, 8)

    # Keeping the same physics model as with previous chapters
    def apply_force(self, force):
        self.acceleration += force

    # Is the Particle alive or dead?
    def is_dead(self):
        return self.lifespan < 0


run()
