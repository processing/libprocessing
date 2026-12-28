# Example 5.3: Stay Within Walls
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Stay Within Walls
# "Made-up" Steering behavior to stay within walls
from processing_py import *

vehicle = None

debug = True
offset = 25


def setup():
    global vehicle
    size(640, 360)
    vehicle = Vehicle(width / 2, height / 2)


def draw():
    background(1.0)

    if debug:
        stroke(0.0)
        no_fill()
        rect_mode(CENTER)
        rect(width / 2, height / 2, width - offset * 2, height - offset * 2)

    # Call the appropriate steering behaviors for our agents
    vehicle.boundaries(offset)

    vehicle.update()
    vehicle.show()


def mouse_pressed():
    global debug
    debug = not debug


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y):
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(3, 4)
        self.position = Vec2(x, y)
        self.r = 6
        self.maxspeed = 3
        self.maxforce = 0.15

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelerationelertion to 0 each cycle
        self.acceleration *= 0

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    def boundaries(self, offset):
        desired = None

        if self.position.x < offset:
            desired = Vec2(self.maxspeed, self.velocity.y)
        elif self.position.x > width - offset:
            desired = Vec2(-self.maxspeed, self.velocity.y)

        if self.position.y < offset:
            desired = Vec2(self.velocity.x, self.maxspeed)
        elif self.position.y > height - offset:
            desired = Vec2(self.velocity.x, -self.maxspeed)

        if desired is not None:
            desired = desired.normalized()
            desired *= self.maxspeed
            steer = desired - self.velocity
            steer = steer.limited(self.maxforce)
            self.apply_force(steer)

    def show(self):
        # Draw a triangle rotated in the direction of velocity
        angle = self.velocity.heading()
        fill(0.5)
        stroke(0.0)
        stroke_weight(2)
        push()
        translate(self.position.x, self.position.y)
        rotate(angle)
        begin_shape()
        vertex(self.r * 2, 0)
        vertex(-self.r * 2, -self.r)
        vertex(-self.r * 2, self.r)
        end_shape(CLOSE)
        pop()


run()
