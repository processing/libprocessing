# Reach 3
# based on code from Keith Peters.
#
# The arm follows the position of the ball by
# calculating the angles with atan2().
from processing_py import *

num_segments = 8
seg_length = 26


class Model:
    def __init__(self):
        self.x = [0.0] * num_segments
        self.y = [0.0] * num_segments
        self.angle = [0.0] * num_segments
        self.x[len(self.x) - 1] = width / 2  # Set base x-coordinate
        self.y[len(self.x) - 1] = height  # Set base y-coordinate
        self.target_x = 0.0
        self.target_y = 0.0

        self.ball_x = 50.0
        self.ball_y = 50.0
        self.ball_x_direction = 1
        self.ball_y_direction = -1


def setup():
    size(640, 360)
    stroke_weight(20.0)
    stroke(1.0, 0.39)
    no_fill()
    return Model()


def draw(m):
    background(0.0)

    stroke_weight(20)
    m.ball_x = m.ball_x + 1.0 * m.ball_x_direction
    m.ball_y = m.ball_y + 0.8 * m.ball_y_direction
    if m.ball_x > width - 25 or m.ball_x < 25:
        m.ball_x_direction *= -1
    if m.ball_y > height - 25 or m.ball_y < 25:
        m.ball_y_direction *= -1
    ellipse(m.ball_x, m.ball_y, 30, 30)

    reach_segment(m, 0, m.ball_x, m.ball_y)
    for i in range(1, num_segments):
        reach_segment(m, i, m.target_x, m.target_y)
    for i in range(len(m.x) - 1, 0, -1):
        position_segment(m, i, i - 1)
    for i in range(len(m.x)):
        segment(m.x[i], m.y[i], m.angle[i], (i + 1) * 2)


def position_segment(m, a, b):
    m.x[b] = m.x[a] + cos(m.angle[a]) * seg_length
    m.y[b] = m.y[a] + sin(m.angle[a]) * seg_length


def reach_segment(m, i, xin, yin):
    dx = xin - m.x[i]
    dy = yin - m.y[i]
    m.angle[i] = atan2(dy, dx)
    m.target_x = xin - cos(m.angle[i]) * seg_length
    m.target_y = yin - sin(m.angle[i]) * seg_length


def segment(x, y, a, sw):
    stroke_weight(sw)
    push_matrix()
    translate(x, y)
    rotate(a)
    line(0, 0, seg_length, 0)
    pop_matrix()


run()
