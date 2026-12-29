# Polar to Cartesian
# by Daniel Shiffman.
#
# Convert a polar coordinate (r,theta) to cartesian (x,y).
# The calculations are x=r*cos(theta) and y=r*sin(theta).
from processing_py import *


class Model:
    def __init__(self):
        # Initialize all values
        self.r = height * 0.45

        # Angle and angular velocity, acceleration
        self.theta = 0
        self.theta_vel = 0
        self.theta_acc = 0.0001


def setup():
    size(640, 360)
    return Model()


def draw(m):
    background(0.0)

    # Translate the origin point to the center of the screen
    translate(width / 2, height / 2)

    # Convert polar to cartesian
    x = m.r * cos(m.theta)
    y = m.r * sin(m.theta)

    # Draw the ellipse at the cartesian coordinate
    ellipse_mode(CENTER)
    no_stroke()
    fill(0.78)
    ellipse(x, y, 32, 32)

    # Apply acceleration and velocity to angle
    m.theta_vel += m.theta_acc
    m.theta += m.theta_vel


run()
