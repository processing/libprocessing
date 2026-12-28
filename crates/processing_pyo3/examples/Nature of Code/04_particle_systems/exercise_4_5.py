# Exercise 4.5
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

# an array of ParticleSystems
emitters = []


def setup():
    size(640, 360)
    print("click to add particle systems")


def draw():
    background(1.0)

    # Looping through backwards to delete
    for i in range(len(emitters) - 1, -1, -1):
        current_emitter = emitters[i]

        current_emitter.run()
        current_emitter.add_particle()

        if current_emitter.is_system_dead():
            # Remove the particle
            emitters.pop(i)


def mouse_pressed():
    emitters.append(Emitter(mouse_x, mouse_y))


class Emitter:
    def __init__(self, x, y):
        self.origin = Vec2(x, y)
        self.particles = []
        # having a set number of particles will allows the system to come to an end
        self.max_num_particles = int(random(100)) + 1
        self.count = 0  # used to keep track of the number of particles in system

    def add_particle(self):
        if self.count < self.max_num_particles:
            self.particles.append(Particle(self.origin.x, self.origin.y))
            self.count += 1

    def run(self):
        # Looping through backwards to delete
        for i in range(len(self.particles) - 1, -1, -1):
            self.particles[i].run()
            if self.particles[i].is_dead():
                # Remove the particle
                self.particles.pop(i)

        # Run every particle
        # ES6 for..of loop
        # https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Statements/for...of
        # https://www.youtube.com/watch?v=Y8sMnRQYr3c
        # for (let particle of this.particles) {
        #   particle.run();
        # }

        # Filter removes any elements of the array that do not pass the test
        # I am also using ES6 arrow snytax
        # https://developer.mozilla.org/en-US/docs/Web/JavaScript/Reference/Functions/Arrow_functions
        # https://www.youtube.com/watch?v=mrYMzpbFz18
        # this.particles = this.particles.filter(particle => !particle.isDead());

        # Without ES6 arrow code would look like:
        # this.particles = this.particles.filter(function(particle) {
        #   return !particle.isDead();
        # });

    # method to check if there are no more particles left alive
    # in a given system
    def is_system_dead(self):
        return len(self.particles) <= 0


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
