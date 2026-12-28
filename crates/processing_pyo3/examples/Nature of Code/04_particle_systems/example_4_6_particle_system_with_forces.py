# Example 4.6: Particle System with Forces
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

emitter = None


def setup():
    global emitter
    size(640, 360)
    background(1.0)
    emitter = Emitter(width / 2, 50)


def draw():
    # Semi-transparent background
    no_stroke()
    fill(1.0, 30 / 255)
    rect(0, 0, width, height)

    # Apply gravity force to all Particles
    gravity = Vec2(0, 0.1)
    emitter.apply_force(gravity)

    emitter.add_particle()
    emitter.run()


class Emitter:
    def __init__(self, x, y):
        self.origin = Vec2(x, y)
        self.particles = []

    def add_particle(self):
        self.particles.append(Particle(self.origin.x, self.origin.y))

    def apply_force(self, force):
        # Using a for of loop to apply the force to all particles
        for particle in self.particles:
            particle.apply_force(force)

    def run(self):
        # Can't use the enhanced loop because checking for particles to delete.
        for i in range(len(self.particles) - 1, -1, -1):
            particle = self.particles[i]
            particle.run()
            if particle.is_dead():
                self.particles.pop(i)


# Simple Particle System


# A simple Particle class
class Particle:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        self.velocity = Vec2(random(-1, 1), random(-2, 0))
        self.acceleration = Vec2(0, 0)
        self.lifespan = 255.0
        self.mass = 1  # Let's do something better here!

    def run(self):
        self.update()
        self.show()

    def apply_force(self, force):
        f = force.copy()
        f /= self.mass
        self.acceleration += f

    # Method to update position
    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration *= 0
        self.lifespan -= 2.0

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
