# P_2_2_2_02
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

# draw the path of an intelligent agent
#
# MOUSE
# position x          : drawing speed
#
# KEYS
# 1-3                 : draw mode
# Delete/Backspace    : clear display
# s                   : save png
from datetime import datetime

from processing_py import *

NORTH = 0
EAST = 1
SOUTH = 2
WEST = 3

angle_count = 7  # 1 - ...
step_size = 3
min_length = 10

# width and brightness of the stroke depend on line length
d_weight = 50
d_stroke = 4


class Model:
    def __init__(self):
        self.direction = SOUTH
        self.angle = get_random_angle(self.direction)

        self.pos_x = int(random(0, width))
        self.pos_y = 5
        self.pos_x_cross = self.pos_x
        self.pos_y_cross = self.pos_y

        self.draw_mode = 1


def setup():
    size(600, 600)
    background(1.0)
    return Model()


def draw(m):
    for i in range(int(mouse_x) + 1):

        # ------ draw dot at current position ------
        stroke_weight(1)
        stroke(0.5)
        point(m.pos_x, m.pos_y)

        # ------ make step ------
        m.pos_x += cos(radians(m.angle)) * step_size
        m.pos_y += sin(radians(m.angle)) * step_size

        # ------ check if agent is near one of the display borders ------
        reached_border = False

        if m.pos_y <= 5:
            m.direction = SOUTH
            reached_border = True
        elif m.pos_x >= width - 5:
            m.direction = WEST
            reached_border = True
        elif m.pos_y >= height - 5:
            m.direction = NORTH
            reached_border = True
        elif m.pos_x <= 5:
            m.direction = EAST
            reached_border = True

        # ------ if agent is crossing his path or border was reached ------
        px = int(m.pos_x)
        py = int(m.pos_y)
        if get(px, py) != color(1.0) or reached_border:
            m.angle = get_random_angle(m.direction)
            distance = dist(m.pos_x, m.pos_y, m.pos_x_cross, m.pos_y_cross)
            if distance >= min_length:
                stroke_weight(distance / d_weight)
                if m.draw_mode == 1:
                    stroke(0.0)
                if m.draw_mode == 2:
                    stroke(hsva(52, 1.0, constrain(distance / d_stroke / 100, 0, 1)))
                if m.draw_mode == 3:
                    stroke(hsva(192, 1.0, 0.64, constrain(distance / d_stroke / 100, 0, 1)))
                line(m.pos_x, m.pos_y, m.pos_x_cross, m.pos_y_cross)
            m.pos_x_cross = m.pos_x
            m.pos_y_cross = m.pos_y


def get_random_angle(the_direction):
    a = (floor(random(-angle_count, angle_count)) + 0.5) * 90.0 / angle_count

    if the_direction == NORTH:
        return a - 90
    if the_direction == EAST:
        return a
    if the_direction == SOUTH:
        return a + 90
    if the_direction == WEST:
        return a + 180

    return 0


def key_released(m):
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        m.draw_mode = 1
    if key == "2":
        m.draw_mode = 2
    if key == "3":
        m.draw_mode = 3


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
