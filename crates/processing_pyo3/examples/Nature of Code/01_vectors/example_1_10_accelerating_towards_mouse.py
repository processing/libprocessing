# Example 1.10: Accelerating Towards the Mouse
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Demonstration of the basics of motion with vector.
# A "Mover" object stores position, velocity, and acceleration as vectors
# The motion is controlled by affecting the acceleration (in this case towards the mouse)
from processing_py import *

mover = None


def setup():
    global mover
    size(640, 360)
    mover = Mover()


def draw():
    background(1.0)

    mover.update()
    mover.show()


class Mover:
    def __init__(self):
        self.position = Vec2(width / 2, height / 2)
        self.velocity = Vec2()
        self.acceleration = Vec2()
        self.topspeed = 5

    def update(self):
        mouse = Vec2(mouse_x, mouse_y)
        # Step 1: Compute direction
        dir = mouse - self.position

        # Step 2: Normalize
        dir = dir.normalized()

        # Step 3: Scale
        dir *= 0.2

        # Steps 2 and 3 could be combined into:
        # dir = dir.with_mag(0.2)

        # Step 4: Accelerate
        self.acceleration = dir

        self.velocity += self.acceleration
        self.velocity = self.velocity.limited(self.topspeed)
        self.position += self.velocity

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        circle(self.position.x, self.position.y, 48)


run()
