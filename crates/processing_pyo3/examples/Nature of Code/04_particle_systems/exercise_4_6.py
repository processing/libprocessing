# Exercise 4.6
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

particle_system = None


def setup():
    global particle_system
    size(640, 360)
    particle_system = System(width / 2 - 50, 50)
    frame_rate(30)  # slowding down the frame rate so you can see the animation more clearly;


def draw():
    background(1.0)
    particle_system.run()


def mouse_pressed():
    particle_system.break_into_peices()


class System:
    def __init__(self, x, y):
        self.origin = Vec2(x, y)

        self.particles = []
        self.rows = int(random(10)) + 2
        self.columns = self.rows

        # having a set number of particles will allows the system to come to an end
        # dealing with a nice square number, will be 4 or bigger
        self.max_num_particles = self.rows * self.columns

        self.count = 0  # used to keep track of the number of particles in system
        self.radius = 16  # radius will shrink as broken objects gets shattered into smaller peices

        self.gravity = Vec2(0, 0.05)  # This force is applied to all particles in this system

        # we are going to make the particle a square made up of smaller squares
        # we will use the starting co-ordinates provided as the center of the top left partticle.
        for i in range(self.rows):
            for j in range(self.columns):
                self.add_particle(x + (j * self.radius), y + (i * self.radius))

    def add_particle(self, x, y):
        if self.count < self.max_num_particles:
            self.particles.append(Particle(x, y, self.radius))
            self.count += 1

    def break_into_peices(self):
        # Looping through backwards to delete
        for particle in self.particles:
            # generate new RandomForce and apply it to each particle
            random_force = Vec2.random()
            particle.apply_force(random_force)

    def run(self):
        # Looping through backwards to delete
        for i in range(len(self.particles) - 1, -1, -1):
            self.particles[i].apply_force(self.gravity)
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
    def __init__(self, x, y, radius):
        self.position = Vec2(x, y)
        self.velocity = Vec2(0, 0)  # starts of stationary
        self.acceleration = Vec2(0, 0)
        self.lifespan = 255
        self.radius = radius

    def run(self):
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
        # I have removed the lifespan which acts as the alpha channel, because I didnt want you to see
        # the individual squares that make up the big square
        stroke(0.5)
        stroke_weight(2)
        fill(0.5)

        rect_mode(CENTER)
        rect(self.position.x, self.position.y, self.radius, self.radius)

    # Is the particle still useful?
    def is_dead(self):
        return self.lifespan < 0.0


run()
