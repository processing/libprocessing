# P_2_2_1_02
#
# Generative Gestaltung, ISBN: 978-3-87439-759-9
# First Edition, Hermann Schmidt, Mainz, 2009
# Hartmut Bohnacker, Benedikt Gross, Julia Laub, Claudius Lazzeroni
# Copyright 2009 Hartmut Bohnacker, Benedikt Gross, Julia Laub, Claudius Lazzeroni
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
# Ported from the Processing original to processing_py.

# draw the path of a stupid agent
#
# MOUSE
# position x          : drawing speed
#
# KEYS
# 1-3                 : draw mode of the agent
# BACKSPACE           : clear display
# s                   : save png
from datetime import datetime

from processing_py import *

NORTH = 0
NORTHEAST = 1
EAST = 2
SOUTHEAST = 3
SOUTH = 4
SOUTHWEST = 5
WEST = 6
NORTHWEST = 7


class Model:
    def __init__(self):
        self.step_size = 1
        self.diameter = 1

        self.draw_mode = 1
        self.counter = 0

        self.pos_x = width / 2
        self.pos_y = height / 2


def setup():
    size(550, 550)

    background(1.0)
    no_stroke()

    return Model()


def draw(m):
    for i in range(int(mouse_x) + 1):
        m.counter += 1

        # random number for the direction of the next step
        if m.draw_mode == 2:
            direction = round(random(0, 3))  # only NORTH, NORTHEAST, EAST possible
        else:
            direction = int(random(0, 7))  # all directions without NORTHWEST

        if direction == NORTH:
            m.pos_y -= m.step_size
        elif direction == NORTHEAST:
            m.pos_x += m.step_size
            m.pos_y -= m.step_size
        elif direction == EAST:
            m.pos_x += m.step_size
        elif direction == SOUTHEAST:
            m.pos_x += m.step_size
            m.pos_y += m.step_size
        elif direction == SOUTH:
            m.pos_y += m.step_size
        elif direction == SOUTHWEST:
            m.pos_x -= m.step_size
            m.pos_y += m.step_size
        elif direction == WEST:
            m.pos_x -= m.step_size
        elif direction == NORTHWEST:
            m.pos_x -= m.step_size
            m.pos_y -= m.step_size

        if m.pos_x > width:
            m.pos_x = 0
        if m.pos_x < 0:
            m.pos_x = width
        if m.pos_y < 0:
            m.pos_y = height
        if m.pos_y > height:
            m.pos_y = 0

        if m.draw_mode == 3:
            if m.counter >= 100:
                m.counter = 0
                fill(hsva(192, 1.0, 0.64, 0.8))
                ellipse(m.pos_x + m.step_size / 2, m.pos_y + m.step_size / 2, m.diameter + 7, m.diameter + 7)

        fill(0.0, 0.4)
        ellipse(m.pos_x + m.step_size / 2, m.pos_y + m.step_size / 2, m.diameter, m.diameter)


def key_released(m):
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        m.draw_mode = 1
        m.step_size = 1
        m.diameter = 1
    if key == "2":
        m.draw_mode = 2
        m.step_size = 1
        m.diameter = 1
    if key == "3":
        m.draw_mode = 3
        m.step_size = 10
        m.diameter = 5


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
