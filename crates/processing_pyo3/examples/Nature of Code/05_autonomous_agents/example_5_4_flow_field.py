# Example 5.4: Flow Field
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Flow Field Following
# Via Reynolds: http://www.red3d.com/cwr/steer/FlowFollow.html
from processing_py import *

# Using this variable to decide whether to draw all the stuff
debug = True

# Flowfield object
flowfield = None
# A list of vehicles
vehicles = []


def setup():
    global flowfield
    print("Hit space bar to toggle debugging lines.<br>Click the mouse to generate a new flow field.")

    size(640, 360)
    # Make a new flow field with "resolution" of 16
    flowfield = FlowField(20)
    # Make a whole bunch of vehicles with random maxspeed and maxforce values
    for i in range(120):
        vehicles.append(Vehicle(random(width), random(height), random(2, 5), random(0.1, 0.5)))


def draw():
    background(1.0)
    # Display the flowfield in "debug" mode
    if debug:
        flowfield.show()
    # Tell all the vehicles to follow the flow field
    for i in range(len(vehicles)):
        vehicles[i].follow(flowfield)
        vehicles[i].run()


def key_pressed():
    global debug
    if key == " ":
        debug = not debug


# Make a new flowfield
def mouse_pressed():
    flowfield.init()


# Flow Field Following
class FlowField:
    def __init__(self, r):
        self.resolution = r
        # Determine the number of columns and rows.
        self.cols = width // self.resolution
        self.rows = height // self.resolution
        # A flow field is a two-dimensional array of vectors. The example includes as separate function to create that array
        self.field = []
        for i in range(self.cols):
            self.field.append([None] * self.rows)
        self.init()

    # The init() function fills the 2D array with vectors
    def init(self):
        # Reseed noise for a new flow field each time
        noise_seed(int(random(10000)))
        xoff = 0
        for i in range(self.cols):
            yoff = 0
            for j in range(self.rows):
                # In this example, use Perlin noise to create the vectors.
                angle = remap(noise(xoff, yoff), 0, 1, 0, TWO_PI)
                self.field[i][j] = Vec2.from_angle(angle)
                yoff += 0.1
            xoff += 0.1

    # Draw every vector
    def show(self):
        for i in range(self.cols):
            for j in range(self.rows):
                w = width // self.cols
                h = height // self.rows
                v = self.field[i][j].with_mag(w * 0.5)
                x = i * w + w / 2
                y = j * h + h / 2
                stroke_weight(1)
                line(x, y, x + v.x, y + v.y)

    # A function to return a Vec2 based on a position
    def lookup(self, position):
        column = constrain(floor(position.x / self.resolution), 0, self.cols - 1)
        row = constrain(floor(position.y / self.resolution), 0, self.rows - 1)
        return self.field[column][row].copy()


# The "Vehicle" class
class Vehicle:
    def __init__(self, x, y, ms, mf):
        self.position = Vec2(x, y)
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(0, 0)
        self.r = 4
        self.maxspeed = ms
        self.maxforce = mf

    def run(self):
        self.update()
        self.borders()
        self.show()

    # Implementing Reynolds' flow field following algorithm
    # http://www.red3d.com/cwr/steer/FlowFollow.html
    def follow(self, flow):
        # What is the vector at that spot in the flow field?
        desired = flow.lookup(self.position)
        # Scale it up by maxspeed
        desired *= self.maxspeed
        # Steering is desired minus velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force
        self.apply_force(steer)

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelerationelertion to 0 each cycle
        self.acceleration *= 0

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


run()
