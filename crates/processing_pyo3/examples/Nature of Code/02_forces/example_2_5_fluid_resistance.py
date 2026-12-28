# Example 2.5: Fluid Resistance
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Forces (Gravity and Fluid Resistence) with Vectors

# Demonstration of multiple force acting on bodies (Mover class)
# Bodies experience gravity continuously
# Bodies experience fluid resistance when in "water"
from processing_py import *

# Five moving bodies
movers = [None] * 9

# Liquid
liquid = None


def setup():
    global liquid
    size(640, 360)
    reset()
    # Create liquid object
    liquid = Liquid(0, height / 2, width, height / 2, 0.1)


def draw():
    background(1.0)

    # Draw liquid
    liquid.show()

    for i in range(len(movers)):
        # Is the Mover in the liquid?
        if liquid.contains(movers[i]):
            # Calculate drag force
            drag_force = liquid.calculate_drag(movers[i])
            # Apply drag force to Mover
            movers[i].apply_force(drag_force)

        # Gravity is scaled by mass here!
        gravity = Vec2(0, 0.1 * movers[i].mass)
        # Apply gravity
        movers[i].apply_force(gravity)

        # Update and display
        movers[i].update()
        movers[i].show()
        movers[i].check_edges()


def mouse_pressed():
    reset()


# Restart all the Mover objects randomly
def reset():
    for i in range(9):
        movers[i] = Mover(40 + i * 70, 0, random(0.5, 3))


class Liquid:
    def __init__(self, x, y, w, h, c):
        self.x = x
        self.y = y
        self.w = w
        self.h = h
        self.c = c

    # Is the Mover in the Liquid?
    def contains(self, mover):
        pos = mover.position
        return (
            pos.x > self.x
            and pos.x < self.x + self.w
            and pos.y > self.y
            and pos.y < self.y + self.h
        )

    # Calculate drag force
    def calculate_drag(self, mover):
        # Magnitude is coefficient * speed squared
        speed = mover.velocity.mag()
        drag_magnitude = self.c * speed * speed

        # Direction is inverse of velocity
        drag_force = mover.velocity.copy()
        drag_force *= -1

        # Scale according to magnitude
        drag_force = drag_force.with_mag(drag_magnitude)
        return drag_force

    def show(self):
        no_stroke()
        fill(0.86)
        rect(self.x, self.y, self.w, self.h)


class Mover:
    def __init__(self, x, y, m):
        self.mass = m
        self.radius = m * 8
        self.position = Vec2(x, y)
        self.velocity = Vec2(0, 0)
        self.acceleration = Vec2(0, 0)

    # Newton's 2nd law: F = M * A
    # or A = F / M
    def apply_force(self, force):
        f = force / self.mass
        self.acceleration += f

    def update(self):
        # Velocity changes according to acceleration
        self.velocity += self.acceleration
        # position changes by velocity
        self.position += self.velocity
        # We must clear acceleration each frame
        self.acceleration *= 0

    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5, 0.5)
        circle(self.position.x, self.position.y, self.radius * 2)

    # Bounce off bottom of window
    def check_edges(self):
        if self.position.y > height - self.radius:
            self.velocity.y *= -0.9  # A little dampening when hitting the bottom
            self.position.y = height - self.radius


run()
