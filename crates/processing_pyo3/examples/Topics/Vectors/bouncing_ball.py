# Bouncing Ball with Vectors
# by Daniel Shiffman.
#
# Demonstration of using vectors to control motion
# of a body. This example is not object-oriented
# See AccelerationWithVectors for an example of how
# to simulate motion using vectors in an object.
from processing_py import *


class Model:
    def __init__(self):
        self.location = Vec2(100, 100)  # Location of shape
        self.velocity = Vec2(1.5, 2.1)  # Velocity of shape
        self.gravity = Vec2(0, 0.2)  # Gravity acts at the shape's acceleration


def setup():
    size(640, 360)
    return Model()


def draw(m):
    background(0.0)

    # Add velocity to the location.
    m.location += m.velocity
    # Add gravity to velocity
    m.velocity += m.gravity

    # Bounce off edges
    if m.location.x > width or m.location.x < 0:
        m.velocity.x = m.velocity.x * -1
    if m.location.y > height:
        # We're reducing velocity ever so slightly
        # when it hits the bottom of the window
        m.velocity.y = m.velocity.y * -0.95
        m.location.y = height

    # Display circle at location vector
    stroke(1.0)
    stroke_weight(2)
    fill(0.5)
    ellipse(m.location.x, m.location.y, 48, 48)


run()
