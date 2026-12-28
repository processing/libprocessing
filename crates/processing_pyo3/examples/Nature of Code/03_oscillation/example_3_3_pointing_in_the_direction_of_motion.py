# Example 3.3: Pointing In The Direction Of Motion
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

from processing_py import *

mover = None


def setup():
    global mover
    size(640, 360)
    mover = Mover()


def draw():
    background(1.0)
    mover.update()
    mover.check_edges()
    mover.display()


class Mover:
    def __init__(self):
        self.position = Vec2(width / 2, height / 2)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)
        self.topspeed = 4
        self.xoff = 1000
        self.yoff = 0
        self.r = 16

    def update(self):
        mouse = Vec2(mouse_x, mouse_y)
        dir = mouse - self.position
        dir = dir.normalized()
        dir *= 0.5
        self.acceleration = dir

        self.velocity += self.acceleration
        self.velocity = self.velocity.limited(self.topspeed)
        self.position += self.velocity

    def display(self):
        angle = self.velocity.heading()

        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        push()
        rect_mode(CENTER)

        translate(self.position.x, self.position.y)
        rotate(angle)
        rect(0, 0, 30, 10)

        pop()

    def check_edges(self):
        if self.position.x > width:
            self.position.x = 0
        elif self.position.x < 0:
            self.position.x = width

        if self.position.y > height:
            self.position.y = 0
        elif self.position.y < 0:
            self.position.y = height


run()
