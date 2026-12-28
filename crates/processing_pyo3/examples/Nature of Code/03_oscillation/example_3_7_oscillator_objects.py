# Example 3.7: Oscillator Objects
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

# An array of objects
oscillators = [None] * 10


def setup():
    size(640, 360)
    # Initialize all objects
    for i in range(10):
        oscillators[i] = Oscillator()


def draw():
    background(1.0)
    # Run all objects
    for i in range(len(oscillators)):
        oscillators[i].update()
        oscillators[i].show()


class Oscillator:
    def __init__(self):
        self.angle = Vec2()
        self.angle_velocity = Vec2(random(-0.05, 0.05), random(-0.05, 0.05))
        self.amplitude = Vec2(
            random(20, width / 2),
            random(20, height / 2),
        )

    def update(self):
        self.angle += self.angle_velocity

    def show(self):
        x = sin(self.angle.x) * self.amplitude.x
        y = sin(self.angle.y) * self.amplitude.y

        push()
        translate(width / 2, height / 2)
        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        line(0, 0, x, y)
        circle(x, y, 32)
        pop()


run()
