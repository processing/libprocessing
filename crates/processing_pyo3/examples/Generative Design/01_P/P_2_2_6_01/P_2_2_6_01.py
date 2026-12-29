# P_2_2_6_01
#
# Generative Gestaltung – Creative Coding im Web
# ISBN: 978-3-87439-902-9, First Edition, Hermann Schmidt, Mainz, 2018
# Benedikt Groß, Hartmut Bohnacker, Julia Laub, Claudius Lazzeroni
# with contributions by Joey Lee and Niels Poldervaart
# Copyright 2018
#
# http://www.generative-gestaltung.de
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
#
# Ported from the p5.js original to processing_py.

# A chain of linked pendulums. Each a little shorter and faster than the one it's linked to.
# Each joint of the pendulum leaves behind its own trail.
#
# KEYS
# 1                   : toggle pendulum
# 2                   : toggle pendulum path
# -                   : decrease speed relation
# +                   : increase speed relation
# arrow down          : decrease length of lines
# arrow up            : increase length of lines
# arrow left          : decrease joints
# arrow right         : increase joints
# del, backspace      : clear screen
# s                   : save png
#
# CONTRIBUTED BY
# [Niels Poldervaart](http://NielsPoldervaart.nl)
from datetime import datetime

from processing_py import *

shape = None

max_angle = 360


class Model:
    def __init__(self):
        self.joints = 5
        self.line_length = 100
        self.speed_relation = 2
        self.center = Vec2(width / 2, height / 2)
        self.pendulum_path = []
        self.angle = 0
        self.speed = 0

        self.show_pendulum = True
        self.show_pendulum_path = True


def setup():
    full_screen()
    no_fill()
    stroke_weight(1)

    m = Model()
    start_drawing(m)
    return m


def start_drawing(m):
    m.pendulum_path = []
    # new empty array for each joint
    for i in range(m.joints):
        m.pendulum_path.append([])

    m.angle = 0
    m.speed = 8 / pow(1.75, m.joints - 1) / pow(2, m.speed_relation - 1)


def draw(m):
    background(1.0)

    m.angle += m.speed

    # each frame, create new positions for each joint
    if m.angle <= max_angle + m.speed:
        # start at the center position
        pos = m.center.copy()

        for i in range(m.joints):
            a = m.angle * pow(m.speed_relation, i)
            if i % 2 == 1:
                a = -a
            next_pos = Vec2.from_angle(radians(a))
            next_pos = next_pos.with_mag((m.joints - i) / m.joints * m.line_length)
            next_pos += pos

            if m.show_pendulum:
                no_stroke()
                fill(0.0, 0.1)
                ellipse(pos.x, pos.y, 4, 4)
                no_fill()
                stroke(0.0, 0.1)
                line(pos.x, pos.y, next_pos.x, next_pos.y)

            m.pendulum_path[i].append(next_pos)
            pos = next_pos

    # draw the path for each joint
    if m.show_pendulum_path:
        stroke_weight(1.6)
        for i in range(len(m.pendulum_path)):
            path = m.pendulum_path[i]

            begin_shape()
            path_hue = remap(i, 0, m.joints, 120, 360)
            stroke(hsva(path_hue, 0.8, 0.6, 0.5))
            for j in range(len(path)):
                vertex(path[j].x, path[j].y)
            end_shape()


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key_code == DELETE or key_code == BACKSPACE:
        start_drawing(m)

    if key_code == UP_ARROW:
        m.line_length += 2
        start_drawing(m)
    if key_code == DOWN_ARROW:
        m.line_length -= 2
        start_drawing(m)
    if key_code == LEFT_ARROW:
        m.joints -= 1
        if m.joints < 1:
            m.joints = 1
        start_drawing(m)
    if key_code == RIGHT_ARROW:
        m.joints += 1
        if m.joints > 10:
            m.joints = 10
        start_drawing(m)

    if key == "+":
        m.speed_relation += 0.5
        if m.speed_relation > 5:
            m.speed_relation = 5
        start_drawing(m)
    if key == "-":
        m.speed_relation -= 0.5
        if m.speed_relation < 2:
            m.speed_relation = 2
        start_drawing(m)

    if key == "1":
        m.show_pendulum = not m.show_pendulum
    if key == "2":
        m.show_pendulum_path = not m.show_pendulum_path


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
