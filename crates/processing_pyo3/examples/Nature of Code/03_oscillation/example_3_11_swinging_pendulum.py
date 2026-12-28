# Example 3.11: Swinging Pendulum
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Pendulum

# A simple pendulum simulation
# Given a pendulum with an angle theta (0 being the pendulum at rest) and a radius r
# we can use sine to calculate the angular component of the gravitational force.

# Gravity Force = Mass * Gravitational Constant;
# Pendulum Force = Gravity Force * sine(theta)
# Angular Acceleration = Pendulum Force / Mass = gravitational acceleration * sine(theta);

# Note this is an ideal world scenario with no tension in the
# pendulum arm, a more realistic formula might be:
# Angular Acceleration = (g / R) * sine(theta)

# For a more substantial explanation, visit:
# http://www.myphysicslab.com/pendulum1.html
from processing_py import *

pendulum = None


def setup():
    global pendulum
    size(640, 360)
    # Make a new Pendulum with an origin position and armlength
    pendulum = Pendulum(width / 2, 30, 175)


def draw():
    background(1.0)
    pendulum.update()
    pendulum.show()

    pendulum.drag()  # for user interaction


def mouse_pressed():
    pendulum.clicked(mouse_x, mouse_y)


def mouse_released():
    pendulum.stop_dragging()


# Pendulum

# A Simple Pendulum Class


# This constructor could be improved to allow a greater variety of pendulums
class Pendulum:
    def __init__(self, x, y, r):
        # Fill all variables
        self.pivot = Vec2(x, y)
        self.bob = Vec2()
        self.r = r
        self.angle = PI / 4
        self.angle_velocity = 0.0
        self.angle_acceleration = 0.0
        self.damping = 0.995  # Arbitrary damping
        self.ballr = 24.0  # Arbitrary ball radius
        self.dragging = False

    # Function to update position
    def update(self):
        # As long as we aren't dragging the pendulum, let it swing!
        if not self.dragging:
            gravity = 0.4  # Arbitrary constant
            self.angle_acceleration = ((-1 * gravity) / self.r) * sin(self.angle)  # Calculate acceleration (see: http://www.myphysicslab.com/pendulum1.html)

            self.angle_velocity += self.angle_acceleration  # Increment velocity
            self.angle += self.angle_velocity  # Increment angle

            self.angle_velocity *= self.damping  # Apply some damping

    def show(self):
        self.bob = Vec2(self.r * sin(self.angle), self.r * cos(self.angle))  # Polar to cartesian conversion
        self.bob += self.pivot  # Make sure the position is relative to the pendulum's origin

        stroke(0.0)
        stroke_weight(2)
        # Draw the arm
        line(self.pivot.x, self.pivot.y, self.bob.x, self.bob.y)
        fill(0.5)
        # Draw the ball
        circle(self.bob.x, self.bob.y, self.ballr * 2)

    # The methods below are for mouse interaction

    # This checks to see if we clicked on the pendulum ball
    def clicked(self, mx, my):
        d = dist(mx, my, self.bob.x, self.bob.y)
        if d < self.ballr:
            self.dragging = True

    # This tells us we are not longer clicking on the ball
    def stop_dragging(self):
        self.angle_velocity = 0  # No velocity once you let go
        self.dragging = False

    def drag(self):
        # If we are draging the ball, we calculate the angle between the
        # pendulum origin and mouse position
        # we assign that angle to the pendulum
        if self.dragging:
            diff = self.pivot - Vec2(mouse_x, mouse_y)  # Difference between 2 points
            self.angle = atan2(-1 * diff.y, diff.x) - radians(90)  # Angle relative to vertical axis


run()
