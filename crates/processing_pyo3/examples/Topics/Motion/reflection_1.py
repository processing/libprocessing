# Non-orthogonal Reflection
# by Ira Greenberg.
#
# Based on the equation (R = 2N(N*L)-L) where R is the
# reflection vector, N is the normal, and L is the incident
# vector.
from processing_py import *

# Variables related to moving ball
r = 6
speed = 3.5


class Model:
    def __init__(self):
        # Position of left hand side of floor
        self.base1 = Vec2(0, height - 150)
        # Position of right hand side of floor
        self.base2 = Vec2(width, height)

        # A list of subpoints along the floor path
        self.coords = []

        # start ellipse at middle top of screen
        self.position = Vec2(width / 2, 0)

        # calculate initial random velocity
        self.velocity = Vec2.random()
        self.velocity *= speed


def setup():
    size(640, 360)

    fill(0.5)
    m = Model()
    create_ground(m)
    return m


def draw(m):
    # draw background
    fill(0.0, 0.05)
    no_stroke()
    rect(0, 0, width, height)

    # draw base
    fill(0.78)
    quad(m.base1.x, m.base1.y, m.base2.x, m.base2.y, m.base2.x, height, 0, height)

    # calculate base top normal
    base_delta = (m.base2 - m.base1).normalized()
    normal = Vec2(-base_delta.y, base_delta.x)

    # draw ellipse
    no_stroke()
    fill(1.0)
    ellipse(m.position.x, m.position.y, r * 2, r * 2)

    # move ellipse
    m.position += m.velocity

    # normalized incidence vector
    incidence = (m.velocity * -1).normalized()

    # detect and handle collision
    for i in range(len(m.coords)):
        # check distance between ellipse and base top coordinates
        if m.position.dist(m.coords[i]) < r:
            # calculate dot product of incident vector and base top normal
            dot = incidence.dot(normal)

            # calculate reflection vector
            # assign reflection vector to direction vector
            m.velocity = Vec2(2 * normal.x * dot - incidence.x, 2 * normal.y * dot - incidence.y)
            m.velocity *= speed

            # draw base top normal at collision point
            stroke(1.0, 0.5, 0.0)
            line(m.position.x, m.position.y, m.position.x - normal.x * 100, m.position.y - normal.y * 100)

    # detect boundary collision
    # right
    if m.position.x > width - r:
        m.position.x = width - r
        m.velocity.x *= -1
    # left
    if m.position.x < r:
        m.position.x = r
        m.velocity.x *= -1
    # top
    if m.position.y < r:
        m.position.y = r
        m.velocity.y *= -1
        # randomize base top
        m.base1.y = random(height - 100, height)
        m.base2.y = random(height - 100, height)
        create_ground(m)


# Calculate variables for the ground
def create_ground(m):
    # calculate length of base top
    base_length = m.base1.dist(m.base2)

    # fill base top coordinate list
    m.coords = []
    for i in range(int(ceil(base_length))):
        c = Vec2()
        c.x = m.base1.x + ((m.base2.x - m.base1.x) / base_length) * i
        c.y = m.base1.y + ((m.base2.y - m.base1.y) / base_length) * i
        m.coords.append(c)


run()
