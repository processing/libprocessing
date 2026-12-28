# Example 5.9: Separation
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Separation
# Via Reynolds: http://www.red3d.com/cwr/steer/
from processing_py import *

# A list of vehicles
vehicles = []


def setup():
    size(640, 360)

    # We are now making random vehicles and storing them in a list
    for i in range(25):
        vehicles.append(Vehicle(random(width), random(height)))


def draw():
    background(1.0)

    for v in vehicles:
        v.separate(vehicles)
        v.update()
        v.borders()
        v.show()


def mouse_dragged():
    vehicles.append(Vehicle(mouse_x, mouse_y))


# Vehicle object
class Vehicle:
    def __init__(self, x, y):
        # All the usual stuff
        self.position = Vec2(x, y)
        self.r = 12
        self.maxspeed = 3  # Maximum speed
        self.maxforce = 0.2  # Maximum steering force
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(0, 0)

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # Separation
    # Method checks for nearby vehicles and steers away
    def separate(self, vehicles):
        # Note how the desired separation is based
        # on the Vehicles size.
        desired_separation = self.r * 2
        sum = Vec2()
        count = 0
        for other in vehicles:
            d = self.position.dist(other.position)
            if self is not other and d > 0 and d < desired_separation:
                diff = self.position - other.position
                # What is the magnitude of the Vec2
                # pointing away from the other vehicle?
                # The closer it is, the more the vehicle should flee.
                # The farther, the less. So the magnitude is set
                # to be inversely proportional to the distance.
                diff = diff.with_mag(1 / d)
                sum += diff
                count += 1
        if count > 0:
            sum = sum.with_mag(self.maxspeed)
            steer = sum - self.velocity
            steer = steer.limited(self.maxforce)
            self.apply_force(steer)

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelertion to 0 each cycle
        self.acceleration *= 0

    def show(self):
        fill(0.5)
        stroke(0.0)
        stroke_weight(2)
        push()
        translate(self.position.x, self.position.y)
        circle(0, 0, self.r)
        pop()

    # Wraparound
    def borders(self):
        if self.position.x < -self.r:
            self.position.x = width + self.r
        if self.position.y < -self.r:
            self.position.y = height + self.r
        if self.position.x > width + self.r:
            self.position.x = -self.r
        if self.position.y > height + self.r:
            self.position.y = -self.r


run()
