# Example 5.11: Flocking
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Demonstration of Craig Reynolds' "Flocking" behavior
# See: http://www.red3d.com/cwr/
# Rules: Cohesion, Separation, Alignment

# Click mouse to add boids into the system
from processing_py import *

flock = None


def setup():
    global flock
    size(640, 360)
    flock = Flock()
    # Add an initial set of boids into the system
    for i in range(120):
        boid = Boid(width / 2, height / 2)
        flock.add_boid(boid)


def draw():
    background(1.0)
    flock.run()


# Add a new boid into the System
def mouse_dragged():
    flock.add_boid(Boid(mouse_x, mouse_y))


# Boid class
# Methods for Separation, Cohesion, Alignment added
class Boid:
    def __init__(self, x, y):
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(random(-1, 1), random(-1, 1))
        self.position = Vec2(x, y)
        self.r = 3.0
        self.maxspeed = 3  # Maximum speed
        self.maxforce = 0.05  # Maximum steering force

    def run(self, boids):
        self.flock(boids)
        self.update()
        self.borders()
        self.show()

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # We accumulate a new acceleration each time based on three rules
    def flock(self, boids):
        sep = self.separate(boids)  # Separation
        ali = self.align(boids)  # Alignment
        coh = self.cohere(boids)  # Cohesion
        # Arbitrarily weight these forces
        sep *= 1.5
        ali *= 1.0
        coh *= 1.0
        # Add the force vectors to acceleration
        self.apply_force(sep)
        self.apply_force(ali)
        self.apply_force(coh)

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelertion to 0 each cycle
        self.acceleration *= 0

    # A method that calculates and applies a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def seek(self, target):
        desired = target - self.position  # A vector pointing from the location to the target
        # Normalize desired and scale to maximum speed
        desired = desired.normalized()
        desired *= self.maxspeed
        # Steering = Desired minus Velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force
        return steer

    def show(self):
        # Draw a triangle rotated in the direction of velocity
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

    # Separation
    # Method checks for nearby boids and steers away
    def separate(self, boids):
        desired_separation = 25
        steer = Vec2(0, 0)
        count = 0
        # For every boid in the system, check if it's too close
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            # If the distance is greater than 0 and less than an arbitrary amount (0 when you are yourself)
            if d > 0 and d < desired_separation:
                # Calculate vector pointing away from neighbor
                diff = self.position - boids[i].position
                diff = diff.normalized()
                diff /= d  # Weight by distance
                steer += diff
                count += 1  # Keep track of how many
        # Average -- divide by how many
        if count > 0:
            steer /= count

        # As long as the vector is greater than 0
        if steer.mag() > 0:
            # Implement Reynolds: Steering = Desired - Velocity
            steer = steer.normalized()
            steer *= self.maxspeed
            steer -= self.velocity
            steer = steer.limited(self.maxforce)
        return steer

    # Alignment
    # For every nearby boid in the system, calculate the average velocity
    def align(self, boids):
        neighbor_distance = 50
        sum = Vec2(0, 0)
        count = 0
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            if d > 0 and d < neighbor_distance:
                sum += boids[i].velocity
                count += 1
        if count > 0:
            sum /= count
            sum = sum.normalized()
            sum *= self.maxspeed
            steer = sum - self.velocity
            steer = steer.limited(self.maxforce)
            return steer
        else:
            return Vec2(0, 0)

    # Cohesion
    # For the average location (i.e. center) of all nearby boids, calculate steering vector towards that location
    def cohere(self, boids):
        neighbor_distance = 50
        sum = Vec2(0, 0)  # Start with empty vector to accumulate all locations
        count = 0
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            if d > 0 and d < neighbor_distance:
                sum += boids[i].position  # Add location
                count += 1
        if count > 0:
            sum /= count
            return self.seek(sum)  # Steer towards the location
        else:
            return Vec2(0, 0)


# Flock object
# Does very little, simply manages the list of all the boids
class Flock:
    def __init__(self):
        # A list for all the boids
        self.boids = []  # Initialize the list

    def run(self):
        for boid in self.boids:
            boid.run(self.boids)  # Passing the entire list of boids to each boid individually

    def add_boid(self, b):
        self.boids.append(b)


run()
