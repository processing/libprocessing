# Example 5.10: Combining Seek and Separate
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
    for i in range(50):
        vehicles.append(Vehicle(random(width), random(height)))


def draw():
    background(1.0)

    for v in vehicles:
        v.apply_behaviors(vehicles)
        v.update()
        v.borders()
        v.show()


# Vehicle object
class Vehicle:
    def __init__(self, x, y):
        # All the usual stuff
        self.position = Vec2(x, y)
        self.r = 6
        self.maxspeed = 3  # Maximum speed
        self.maxforce = 0.2  # Maximum steering force
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(0, 0)

    def apply_behaviors(self, vehicles):
        separate_force = self.separate(vehicles)
        seek_force = self.seek(Vec2(mouse_x, mouse_y))

        separate_force *= 1.5
        seek_force *= 0.5

        self.apply_force(separate_force)
        self.apply_force(seek_force)

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # Separation
    # Method checks for nearby vehicles and steers away
    def separate(self, vehicles):
        desired_separation = self.r * 2
        sum = Vec2()
        count = 0
        # For every vehicle in the system, check if it's too close
        for other in vehicles:
            d = self.position.dist(other.position)
            # If the distance is greater than 0 and less than an arbitrary amount (0 when you are yourself)
            if self is not other and d > 0 and d < desired_separation:
                # Calculate vector pointing away from neighbor
                diff = self.position - other.position
                diff = diff.with_mag(1 / d)  # Weight by distance
                sum += diff
                count += 1  # Keep track of how many
        # Average -- divide by how many
        if count > 0:
            sum /= count
            # Our desired vector is the average scaled to maximum speed
            sum = sum.with_mag(self.maxspeed)
            # Implement Reynolds: Steering = Desired - Velocity
            sum -= self.velocity
            sum = sum.limited(self.maxforce)
        return sum

    # A method that calculates a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def seek(self, target):
        desired = target - self.position  # A vector pointing from the location to the target

        # Normalize desired and scale to maximum speed
        desired = desired.normalized()
        desired *= self.maxspeed
        # Steering = Desired minus velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force
        return steer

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
        circle(0, 0, self.r * 2)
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
