# Example 5.1: Seek
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Seeking "vehicle" follows the mouse position

# Implements Craig Reynold's autonomous steering behaviors
# One vehicle "seeks"
# See: http://www.red3d.com/cwr/
from processing_py import *

vehicle = None


def setup():
    global vehicle
    size(640, 360)
    vehicle = Vehicle(width / 2, height / 2)


def draw():
    background(1.0)

    mouse = Vec2(mouse_x, mouse_y)

    # Draw an ellipse at the mouse position
    fill(0.5)
    stroke(0.0)
    stroke_weight(2)
    circle(mouse.x, mouse.y, 48)

    # Call the appropriate steering behaviors for our agents
    vehicle.seek(mouse)
    vehicle.update()
    vehicle.show()


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)
        self.r = 6
        self.maxspeed = 8
        self.maxforce = 0.2

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset acceleration to 0 each cycle
        self.acceleration *= 0

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # A method that calculates a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def seek(self, target):
        desired = target - self.position  # A vector pointing from the location to the target

        # Scale to maximum speed
        desired = desired.with_mag(self.maxspeed)

        # Steering = Desired minus velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force

        self.apply_force(steer)

    def show(self):
        # Vehicle is a triangle pointing in the direction of velocity
        angle = self.velocity.heading()
        fill(0.5)
        stroke(0.0)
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
