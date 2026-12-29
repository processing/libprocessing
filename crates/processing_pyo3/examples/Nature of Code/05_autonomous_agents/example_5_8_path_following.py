# Example 5.8: Path Following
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
import math


class Model:
    def __init__(self):
        # Using this variable to decide whether to draw all the stuff
        self.debug = True

        # A path object (series of connected points)
        self.path = new_path()

        # Two vehicles
        # Each vehicle has different maxspeed and maxforce for demo purposes
        self.car1 = Vehicle(0, height / 2, 2, 0.04)
        self.car2 = Vehicle(0, height / 2, 3, 0.1)


def setup():
    print("Hit space bar to toggle debugging lines.<br>Click the mouse to generate a new path.")

    size(640, 360)
    return Model()


def draw(m):
    background(1.0)
    # Display the path
    m.path.show()
    # The boids follow the path
    m.car1.follow(m.path, m.debug)
    m.car2.follow(m.path, m.debug)
    # Call the generic run method (update, borders, display, etc.)
    m.car1.run()
    m.car2.run()

    # Check if it gets to the end of the path since it's not a loop
    m.car1.borders(m.path)
    m.car2.borders(m.path)


def new_path():
    # A path is a series of connected points
    # A more sophisticated path might be a curve
    path = Path()
    path.add_point(-20, height / 2)
    path.add_point(random(0, width / 2), random(0, height))
    path.add_point(random(width / 2, width), random(0, height))
    path.add_point(width + 20, height / 2)
    return path


def key_pressed(m):
    if key == " ":
        m.debug = not m.debug


def mouse_pressed(m):
    m.path = new_path()


# Path Following
class Path:
    def __init__(self):
        # A path has a radius, i.e how far is it ok for the vehicle to wander off
        self.radius = 20
        # A Path is a list of points (Vec2 objects)
        self.points = []

    # Add a point to the path
    def add_point(self, x, y):
        point = Vec2(x, y)
        self.points.append(point)

    def get_start(self):
        return self.points[0]

    def get_end(self):
        return self.points[len(self.points) - 1]

    # Draw the path
    def show(self):
        # Draw thick line for radius
        stroke(0.78)
        stroke_weight(self.radius * 2)
        no_fill()
        begin_shape()
        for path_point in self.points:
            vertex(path_point.x, path_point.y)
        end_shape()
        # Draw thin line for center of path
        stroke(0.0)
        stroke_weight(1)
        no_fill()
        begin_shape()
        for path_point in self.points:
            vertex(path_point.x, path_point.y)
        end_shape()


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y, ms, mf):
        self.position = Vec2(x, y)
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(2, 0)
        self.r = 4
        self.maxspeed = ms  # || 4
        self.maxforce = mf  # || 0.1

    def run(self):
        self.update()
        self.show()

    # This function implements Craig Reynolds' path following algorithm
    # http://www.red3d.com/cwr/steer/PathFollow.html
    def follow(self, path, debug):
        # Predict location 50 (arbitrary choice) frames ahead
        # This could be based on speed
        future = self.velocity.with_mag(50)
        future += self.position

        # Now we must find the normal to the path from the predicted location
        # We look at the normal for each line segment and pick out the closest one
        target = None
        normal = None
        world_record = math.inf  # Start with a very high record distance that can easily be beaten

        # Loop through all points of the path
        for i in range(len(path.points) - 1):
            # Look at a line segment
            a = path.points[i]
            b = path.points[i + 1]

            # Get the normal point to that line
            normal_point = get_normal_point(future, a, b)
            # This only works because we know our path goes from left to right
            # We could have a more sophisticated test to tell if the point is in the line segment or not
            if normal_point.x < a.x or normal_point.x > b.x:
                # This is something of a hacky solution, but if it's not within the line segment
                # consider the normal to just be the end of the line segment (point b)
                normal_point = b.copy()

            # How far away are we from the path?
            distance = future.dist(normal_point)
            # Did we beat the record and find the closest line segment?
            if distance < world_record:
                world_record = distance
                # If so the target we want to steer towards is the normal
                normal = normal_point
                target = normal_point.copy()

                # Look at the direction of the line segment so we can seek a little bit ahead of the normal
                dir = b - a
                # This is an oversimplification
                # Should be based on distance to path & velocity
                dir = dir.with_mag(10)
                target += dir

        # Only if the distance is greater than the path's radius do we bother to steer
        if world_record > path.radius and target is not None:
            self.seek(target)

        # Draw the debugging stuff
        if debug:
            # Draw predicted future location
            stroke(0.0)
            fill(0.5)
            line(self.position.x, self.position.y, future.x, future.y)
            ellipse(future.x, future.y, 4, 4)

            # Draw normal location
            if normal is not None:
                stroke(0.0)
                fill(0.5)
                circle(normal.x, normal.y, 4)
                # Draw actual target (red if steering towards it)
                line(future.x, future.y, normal.x, normal.y)
                if world_record > path.radius:
                    fill(1.0, 0.0, 0.0)
                no_stroke()
                if target is not None:
                    circle(target.x, target.y, 8)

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
    def borders(self, path):
        if self.position.x > path.get_end().x + self.r:
            self.position.x = path.get_start().x - self.r
            self.position.y = path.get_start().y + (self.position.y - path.get_end().y)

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


# A function to get the normal point from a point (p) to a line segment (a-b)
# This function could be optimized to make fewer new Vector objects
def get_normal_point(p, a, b):
    # Vector from a to p
    ap = p - a
    # Vector from a to b
    ab = b - a
    ab = ab.normalized()  # Normalize the line
    # Project vector "diff" onto line by using the dot product
    ab *= ap.dot(ab)
    normal_point = a + ab
    return normal_point


run()
