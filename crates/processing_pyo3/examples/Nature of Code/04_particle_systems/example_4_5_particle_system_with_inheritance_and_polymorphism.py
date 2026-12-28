# Example 4.5: Particle System with Inheritance and Polymorphism
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Particles are generated each cycle through draw(),
# fall with gravity and fade out over time
# A ParticleSystem object manages a variable size
# list of particles.
from processing_py import *

emitter = None


def setup():
    global emitter
    size(640, 360)
    emitter = Emitter(width / 2, 50)


def draw():
    background(1.0)
    emitter.add_particle()
    emitter.run()


class Emitter:
    def __init__(self, x, y):
        self.origin = Vec2(x, y)
        self.particles = []

    def add_particle(self):
        r = random(1)
        if r < 0.5:
            self.particles.append(Particle(self.origin.x, self.origin.y))
        else:
            self.particles.append(Confetti(self.origin.x, self.origin.y))

    def run(self):
        for i in range(len(self.particles) - 1, -1, -1):
            p = self.particles[i]
            p.run()
            if p.is_dead():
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


# Child class constructor
class Confetti(Particle):
    def __init__(self, x, y):
        super().__init__(x, y)

    # Override the show method
    def show(self):
        angle = remap(self.position.x, 0, width, 0, TWO_PI * 2)

        rect_mode(CENTER)
        fill(0.5, self.lifespan / 255)
        stroke(0.0, self.lifespan / 255)
        stroke_weight(2)
        push()
        translate(self.position.x, self.position.y)
        rotate(angle)
        square(0, 0, 12)
        pop()


run()
