# Example 5.2: Arrive
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Arriving "vehicle" follows the mouse position

# Implements Craig Reynold's autonomous steering behaviors
# One vehicle "arrive"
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
    vehicle.arrive(mouse)
    vehicle.update()
    vehicle.show()


def mouse_pressed():
    save("screenshot.png")


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y):
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(0, -2)
        self.position = Vec2(x, y)
        self.r = 6
        self.maxspeed = 4
        self.maxforce = 0.1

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

    # A method that calculates a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def arrive(self, target):
        desired = target - self.position  # A vector pointing from the location to the target
        d = desired.mag()
        # Scale with arbitrary damping within 100 pixels
        if d < 100:
            m = remap(d, 0, 100, 0, self.maxspeed)
            desired = desired.with_mag(m)
        else:
            desired = desired.with_mag(self.maxspeed)

        # Steering = Desired minus Velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force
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
