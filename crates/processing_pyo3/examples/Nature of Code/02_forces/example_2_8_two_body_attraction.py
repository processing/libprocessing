# Example 2.8: Two Body Attraction
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Mutual Attract
from processing_py import *

body_a = None
body_b = None

G = 1


def setup():
    global body_a, body_b
    size(640, 360)
    body_a = Body(320, 60)
    body_b = Body(320, 300)
    body_a.velocity = Vec2(1, 0)
    body_b.velocity = Vec2(-1, 0)


def draw():
    background(1.0)

    body_a.attract(body_b)
    body_b.attract(body_a)

    body_a.update()
    body_a.show()
    body_b.update()
    body_b.show()


# Gravitational Attraction
# The Nature of Code
# The Coding Train / Daniel Shiffman
# https://youtu.be/EpgB3cNhKPM
# https://thecodingtrain.com/learning/nature-of-code/2.5-gravitational-attraction.html
# https://editor.p5js.org/codingtrain/sketches/MkLraatd
class Body:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)
        self.mass = 8
        self.r = sqrt(self.mass) * 2

    def attract(self, body):
        force = self.position - body.position
        d = constrain(force.mag(), 5, 25)
        G = 1
        strength = (G * (self.mass * body.mass)) / (d * d)
        force = force.with_mag(strength)
        body.apply_force(force)

    def apply_force(self, force):
        f = force / self.mass
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration = Vec2(0, 0)

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.39)
        circle(self.position.x, self.position.y, self.r * 4)


run()
