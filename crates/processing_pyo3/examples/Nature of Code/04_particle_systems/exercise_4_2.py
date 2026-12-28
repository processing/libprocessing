# Exercise 4.2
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

        # adding angularVelocity and angular acceleration;
        # For demonstration purposes, the Particle will have a random angular acceleration
        self.angular_acceleration = random(0, 0.2)
        self.angular_velocity = 0
        self.angle = 0

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.lifespan -= 2.0
        self.acceleration *= 0

        self.angular_velocity += self.angular_acceleration
        self.angle += self.angular_velocity

    def show(self):
        stroke(0.0, self.lifespan / 255)
        fill(0.0, self.lifespan / 255)

        # save the state of the current grid
        push_matrix()
        rect_mode(CENTER)
        translate(self.position.x, self.position.y)
        rotate(radians(self.angle))

        # decide to change circle to rectangle so you could see the rotation more clearly
        rect(0, 0, 20, 20)

        # return the original state of the grid
        pop_matrix()

    # Keeping the same physics model as with previous chapters
    def apply_force(self, force):
        self.acceleration += force

    # Is the Particle alive or dead?
    def is_dead(self):
        return self.lifespan < 0


run()
