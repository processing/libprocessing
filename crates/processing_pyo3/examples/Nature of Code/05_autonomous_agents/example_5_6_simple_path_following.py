# Example 5.6: Simple Path Following
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Path Following
# Path is a just a straight line in this example
# Via Reynolds: # http://www.red3d.com/cwr/steer/PathFollow.html
from processing_py import *

# Using this variable to decide whether to draw all the stuff
debug = True

# A path object (series of connected points)
path = None

# Two vehicles
vehicle1 = None
vehicle2 = None


def setup():
    global path, vehicle1, vehicle2
    print("Hit space bar to toggle debugging lines.")

    size(640, 360)
    path = Path()

    # Each vehicle has different maxspeed and maxforce for demo purposes
    vehicle1 = Vehicle(0, height / 2, 2, 0.02)
    vehicle2 = Vehicle(0, height / 2, 3, 0.05)


def draw():
    background(1.0)
    # Display the path
    path.show()
    # The boids follow the path
    vehicle1.follow(path)
    vehicle2.follow(path)
    # Call the generic run method (update, borders, display, etc.)
    vehicle1.run()
    vehicle2.run()

    # Check if it gets to the end of the path since it's not a loop
    vehicle1.borders(path)
    vehicle2.borders(path)


def key_pressed():
    global debug
    if key == " ":
        debug = not debug


# Path Following
class Path:
    def __init__(self):
        # A path has a radius, i.e how far is it ok for the boid to wander off
        self.radius = 20
        # A Path is line between two points (Vec2 objects)
        self.start = Vec2(0, height / 3)
        self.end = Vec2(width, 2 * height / 3)

    # Draw the path
    def show(self):
        stroke_weight(self.radius * 2)
        stroke(0.0, 0.2)
        line(self.start.x, self.start.y, self.end.x, self.end.y)

        stroke_weight(1)
        stroke(0.0)
        line(self.start.x, self.start.y, self.end.x, self.end.y)


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y, maxspeed, maxforce):
        self.position = Vec2(x, y)
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(2, 0)
        self.r = 4
        self.maxspeed = maxspeed
        self.maxforce = maxforce

    def run(self):
        self.update()
        self.show()

    # This function implements Craig Reynolds' path following algorithm
    # http://www.red3d.com/cwr/steer/PathFollow.html
    def follow(self, path):
        # Step 1: Predict the vehicles future position.
        future = self.velocity.with_mag(25)
        future += self.position

        # Step 2: Find the normal point along the path.
        normal_point = get_normal_point(future, path.start, path.end)

        # Step 3: Move a little further along the path and set a target.
        b = path.end - path.start
        b = b.with_mag(25)
        target = normal_point + b

        # Step 4: If we are off the path,
        # seek that target in order to stay on the path.
        distance = normal_point.dist(future)
        if distance > path.radius:
            self.seek(target)

        # Draw the debugging stuff
        if debug:
            fill(0.5)
            stroke(0.0)
            line(self.position.x, self.position.y, future.x, future.y)
            ellipse(future.x, future.y, 4, 4)

            # Draw normal location
            fill(0.5)
            stroke(0.0)
            line(future.x, future.y, normal_point.x, normal_point.y)
            ellipse(normal_point.x, normal_point.y, 4, 4)
            stroke(0.0)
            if distance > path.radius:
                fill(1.0, 0.0, 0.0)
            no_stroke()
            ellipse(target.x + b.x, target.y + b.y, 8, 8)

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # A method that calculates and applies a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def seek(self, target):
        desired = target - self.position  # A vector pointing from the position to the target

        # If the magnitude of desired equals 0, skip out of here
        # (We could optimize this to check if x and y are 0 to avoid mag() square root
        if desired.mag() == 0:
            return

        # Normalize desired and scale to maximum speed
        desired = desired.normalized()
        desired *= self.maxspeed
        # Steering = Desired minus Velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force

        self.apply_force(steer)

    # Method to update position
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelerationelertion to 0 each cycle
        self.acceleration *= 0

    # Wraparound
    def borders(self, p):
        if self.position.x > p.end.x + self.r:
            self.position.x = p.start.x - self.r
            self.position.y = p.start.y + (self.position.y - p.end.y)

    def show(self):
        # Draw a triangle rotated in the direction of velocity
        theta = self.velocity.heading()
        fill(0.5)
        stroke(0.0)
        stroke_weight(2)
        push()
        translate(self.position.x, self.position.y)
        rotate(theta)
        begin_shape()
        vertex(self.r * 2, 0)
        vertex(-self.r * 2, -self.r)
        vertex(-self.r * 2, self.r)
        end_shape(CLOSE)
        pop()


# A function to get the normal point from position to a line segment (a-b)
# This function could be optimized to make fewer new Vector objects
def get_normal_point(position, a, b):
    # Vector that points from a to position
    vector_a = position - a
    # Vector that points from a to b
    vector_b = b - a

    # Using the dot product for scalar projection
    vector_b = vector_b.normalized()
    vector_b *= vector_a.dot(vector_b)
    # Finding the normal point along the line segment
    normal_point = a + vector_b

    return normal_point


run()
