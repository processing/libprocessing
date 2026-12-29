# Soft Body
# by Ira Greenberg.
#
# Softbody dynamics simulation using curve_vertex() and curve_tightness().
from processing_py import *

radius = 45
springing = 0.0009
damping = 0.98

# corner nodes
nodes = 5


class Model:
    def __init__(self):
        # center shape in window
        self.center_x = width / 2
        self.center_y = height / 2

        self.rot_angle = -90
        self.accel_x = 0.0
        self.accel_y = 0.0

        self.node_start_x = [0.0] * nodes
        self.node_start_y = [0.0] * nodes
        self.node_x = [0.0] * nodes
        self.node_y = [0.0] * nodes
        self.angle = [0.0] * nodes
        self.frequency = [0.0] * nodes
        # initialize frequencies for corner nodes
        for i in range(nodes):
            self.frequency[i] = random(5, 12)

        # soft-body dynamics
        self.organic_constant = 1.0


def setup():
    size(640, 360)
    no_stroke()
    frame_rate(30)
    return Model()


def draw(m):
    # fade background
    fill(0.0, 0.39)
    rect(0, 0, width, height)
    draw_shape(m)
    move_shape(m)


def draw_shape(m):
    # calculate node starting positions
    for i in range(nodes):
        m.node_start_x[i] = m.center_x + cos(radians(m.rot_angle)) * radius
        m.node_start_y[i] = m.center_y + sin(radians(m.rot_angle)) * radius
        m.rot_angle += 360.0 / nodes

    # draw polygon
    curve_tightness(m.organic_constant)
    fill(1.0)
    begin_shape()
    for i in range(nodes):
        curve_vertex(m.node_x[i], m.node_y[i])
    for i in range(nodes - 1):
        curve_vertex(m.node_x[i], m.node_y[i])
    end_shape(CLOSE)


def move_shape(m):
    # move center point
    delta_x = mouse_x - m.center_x
    delta_y = mouse_y - m.center_y

    # create springing effect
    delta_x *= springing
    delta_y *= springing
    m.accel_x += delta_x
    m.accel_y += delta_y

    # move predator's center
    m.center_x += m.accel_x
    m.center_y += m.accel_y

    # slow down springing
    m.accel_x *= damping
    m.accel_y *= damping

    # change curve tightness
    m.organic_constant = 1 - ((abs(m.accel_x) + abs(m.accel_y)) * 0.1)

    # move nodes
    for i in range(nodes):
        m.node_x[i] = m.node_start_x[i] + sin(radians(m.angle[i])) * (m.accel_x * 2)
        m.node_y[i] = m.node_start_y[i] + sin(radians(m.angle[i])) * (m.accel_y * 2)
        m.angle[i] += m.frequency[i]


run()
