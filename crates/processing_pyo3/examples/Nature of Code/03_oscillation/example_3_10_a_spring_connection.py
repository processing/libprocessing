# Example 3.10: A Spring Connection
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

# Mover object
bob = None

# Spring object
spring = None


def setup():
    global spring, bob
    size(640, 360)
    # Create objects at starting position
    # Note third argument in Spring constructor is "rest length"
    spring = Spring(width / 2, 30, 100)
    bob = Bob(width / 2, 100)


def draw():
    background(1.0)

    # Apply a gravity force to the bob
    gravity = Vec2(0, 2)
    bob.apply_force(gravity)

    # Update bob
    bob.update()
    bob.handle_drag(mouse_x, mouse_y)

    # Connect the bob to the spring (this calculates the force)
    spring.connect(bob)

    # Constrain spring distance between min and max
    spring.constrain_length(bob, 30, 200)

    # Draw everything
    spring.show_line(bob)  # Draw a line between spring and bob
    bob.show()
    spring.show()


def mouse_pressed():
    bob.handle_click(mouse_x, mouse_y)


def mouse_released():
    bob.stop_dragging()


# Bob object, just like our regular Mover (location, velocity, acceleration, mass)
class Bob:
    def __init__(self, x, y):
        self.position = Vec2(x, y)
        self.velocity = Vec2()
        self.acceleration = Vec2()
        self.mass = 24
        # Arbitrary damping to simulate friction / drag
        self.damping = 0.98
        # For user interaction
        self.drag_offset = Vec2()
        self.dragging = False

    # Standard Euler integration
    def update(self):
        self.velocity += self.acceleration
        self.velocity *= self.damping
        self.position += self.velocity
        self.acceleration *= 0

    # Newton's law: F = M * A
    def apply_force(self, force):
        f = force.copy()
        f /= self.mass
        self.acceleration += f

    # Draw the bob
    def show(self):
        stroke(0.0)
        stroke_weight(2)
        fill(0.5)
        if self.dragging:
            fill(0.78)
        circle(self.position.x, self.position.y, self.mass * 2)

    def handle_click(self, mx, my):
        d = dist(mx, my, self.position.x, self.position.y)
        if d < self.mass:
            self.dragging = True
            self.drag_offset.x = self.position.x - mx
            self.drag_offset.y = self.position.y - my

    def stop_dragging(self):
        self.dragging = False

    def handle_drag(self, mx, my):
        if self.dragging:
            self.position.x = mx + self.drag_offset.x
            self.position.y = my + self.drag_offset.y


# Nature of Code
# Daniel Shiffman
# Chapter 3: Oscillation


# Object to describe an anchor point that can connect to "Bob" objects via a spring
# Thank you: http://www.myphysicslab.com/spring2d.html
class Spring:
    def __init__(self, x, y, len):
        self.anchor = Vec2(x, y)
        self.rest_length = len
        self.k = 0.2

    # Calculate and apply spring force
    def connect(self, bob):
        # Vector pointing from anchor to bob location
        force = bob.position - self.anchor
        # What is distance
        current_length = force.mag()
        # Stretch is difference between current distance and rest length
        stretch = current_length - self.rest_length

        # Direction and magnitude together!
        force = force.with_mag(-1 * self.k * stretch)

        # Call apply_force() right here!
        bob.apply_force(force)

    def constrain_length(self, bob, minlen, maxlen):
        # Vector pointing from Bob to Anchor
        direction = bob.position - self.anchor
        len = direction.mag()

        # Is it too short?
        if len < minlen:
            direction = direction.with_mag(minlen)
            # Keep position within constraint.
            bob.position = self.anchor + direction
            bob.velocity *= 0
            # Is it too long?
        elif len > maxlen:
            direction = direction.with_mag(maxlen)
            # Keep position within constraint.
            bob.position = self.anchor + direction
            bob.velocity *= 0

    # Draw the anchor.
    def show(self):
        fill(0.5)
        circle(self.anchor.x, self.anchor.y, 10)

    # Draw the spring connection between Bob position and anchor.
    def show_line(self, bob):
        stroke(0.0)
        line(bob.position.x, bob.position.y, self.anchor.x, self.anchor.y)


run()
