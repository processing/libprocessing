# Bouncing Ball with Vectors
# by Daniel Shiffman.
#
# Demonstration of using vectors to control motion
# of a body. This example is not object-oriented
# See AccelerationWithVectors for an example of how
# to simulate motion using vectors in an object.
from processing_py import *

location = None  # Location of shape
velocity = None  # Velocity of shape
gravity = None  # Gravity acts at the shape's acceleration


def setup():
    global location, velocity, gravity
    size(640, 360)
    location = Vec2(100, 100)
    velocity = Vec2(1.5, 2.1)
    gravity = Vec2(0, 0.2)


def draw():
    global location, velocity
    background(0.0)

    # Add velocity to the location.
    location += velocity
    # Add gravity to velocity
    velocity += gravity

    # Bounce off edges
    if location.x > width or location.x < 0:
        velocity.x = velocity.x * -1
    if location.y > height:
        # We're reducing velocity ever so slightly
        # when it hits the bottom of the window
        velocity.y = velocity.y * -0.95
        location.y = height

    # Display circle at location vector
    stroke(1.0)
    stroke_weight(2)
    fill(0.5)
    ellipse(location.x, location.y, 48, 48)


run()
