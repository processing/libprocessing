# Example 2.6: Attraction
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

# A Mover and an Attractor
mover = None
attractor = None

# Gravitational constant (for global scaling)
G = 1


def setup():
    global mover, attractor
    size(640, 360)
    mover = Mover(300, 50, 2)
    attractor = Attractor()


def draw():
    background(1.0)

    force = attractor.attract(mover)
    mover.apply_force(force)
    mover.update()

    attractor.show()
    mover.show()


def mouse_moved():
    attractor.handle_hover(mouse_x, mouse_y)


def mouse_pressed():
    attractor.handle_press(mouse_x, mouse_y)


def mouse_dragged():
    attractor.handle_hover(mouse_x, mouse_y)
    attractor.handle_drag(mouse_x, mouse_y)


def mouse_released():
    attractor.stop_dragging()


# An object for a draggable attractive body in our world
class Attractor:
    def __init__(self):
        self.position = Vec2(width / 2, height / 2)
        self.mass = 20
        self.drag_offset = Vec2(0, 0)
        self.dragging = False
        self.rollover = False

    def attract(self, mover):
        # Calculate direction of force
        force = self.position - mover.position
        # Distance between objects
        distance = force.mag()
        # Limiting the distance to eliminate "extreme" results for very close or very far objects
        distance = constrain(distance, 5, 25)

        # Calculate gravitional force magnitude
        strength = (G * self.mass * mover.mass) / (distance * distance)
        # Get force vector --> magnitude * direction
        force = force.with_mag(strength)
        return force

    # Method to display
    def show(self):
        stroke_weight(4)
        stroke(0.0)
        if self.dragging:
            fill(0.2)
        elif self.rollover:
            fill(0.39)
        else:
            fill(0.69, 0.78)
        circle(self.position.x, self.position.y, self.mass * 2)

    # The methods below are for mouse interaction
    def handle_press(self, mx, my):
        d = dist(mx, my, self.position.x, self.position.y)
        if d < self.mass:
            self.dragging = True
            self.drag_offset.x = self.position.x - mx
            self.drag_offset.y = self.position.y - my

    def handle_hover(self, mx, my):
        d = dist(mx, my, self.position.x, self.position.y)
        if d < self.mass:
            self.rollover = True
        else:
            self.rollover = False

    def stop_dragging(self):
        self.dragging = False

    def handle_drag(self, mx, my):
        if self.dragging:
            self.position.x = mx + self.drag_offset.x
            self.position.y = my + self.drag_offset.y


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


run()
