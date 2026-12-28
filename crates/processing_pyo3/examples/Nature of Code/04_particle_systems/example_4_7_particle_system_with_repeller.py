# Example 4.7: Particle System with Repeller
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

# One ParticleSystem
emitter = None

# One repeller
repeller = None


def setup():
    global emitter, repeller
    size(640, 360)
    emitter = Emitter(width / 2, 60)
    repeller = Repeller(width / 2, 250)


def draw():
    background(1.0)
    emitter.add_particle()
    # We're applying a universal gravity.
    gravity = Vec2(0, 0.1)
    emitter.apply_force(gravity)
    # Applying the repeller
    emitter.apply_repeller(repeller)
    emitter.run()

    repeller.show()


# The Emitter manages all the particles.
class Emitter:
    def __init__(self, x, y):
        self.origin = Vec2(x, y)
        self.particles = []

    def add_particle(self):
        self.particles.append(Particle(self.origin.x, self.origin.y))

    def apply_force(self, force):
        # Applying a force as a Vec2
        for particle in self.particles:
            particle.apply_force(force)

    def apply_repeller(self, repeller):
        # Calculating a force for each Particle based on a Repeller
        for particle in self.particles:
            force = repeller.repel(particle)
            particle.apply_force(force)

    def run(self):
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

    def run(self):
        self.update()
        self.show()

    def apply_force(self, f):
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


class Repeller:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        # How strong is the repeller?
        self.power = 150

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        circle(self.position.x, self.position.y, 32)

    def repel(self, particle):
        # This is the same repel algorithm we used in Chapter 2: forces based on gravitational attraction.
        force = self.position - particle.position
        distance = force.mag()
        distance = constrain(distance, 5, 50)
        strength = (-1 * self.power) / (distance * distance)
        force = force.with_mag(strength)
        return force


run()
