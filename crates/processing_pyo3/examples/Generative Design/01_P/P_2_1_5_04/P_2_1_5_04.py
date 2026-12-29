# P_2_1_5_04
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

# Drawing tool for creating moire effect compositions using
# smooth path of any length, width, smoothness and colour.
#
# MOUSE
# mouse               : click and drag to draw moire pattern path
#
# KEYS
# 1                   : set color to red
# 2                   : set color to green
# 3                   : set color to blue
# 4                   : set color to black
# arrow right         : increase smoothness
# arrow left          : decrease smoothness
# arrow up            : increase rectangle width
# arrow down          : decrease rectangle width
# s                   : save png
#
# CONTRIBUTED BY
# [Niels Poldervaart](http://NielsPoldervaart.nl)
from datetime import datetime

from processing_py import *


class Shape:
    def __init__(self, h, c):
        self.shape_path = []
        self.h = h
        self.c = c

    def add_pos(self, x, y, smoothness):
        new_pos = Vec2(x, y)
        last_pos = self.get_last_pos()
        if len(self.shape_path) == 0 or (last_pos and new_pos.dist(last_pos) > smoothness):
            self.shape_path.append(new_pos)

    def get_last_pos(self):
        if len(self.shape_path) == 0:
            return None
        return self.shape_path[len(self.shape_path) - 1]

    def draw(self):
        stroke(self.c)
        i = -self.h / 2
        while i < self.h / 2:
            begin_shape()
            for index in range(len(self.shape_path)):
                pos = self.shape_path[index]
                if index > 0:
                    previous_pos = self.shape_path[index - 1]
                    a = atan2(previous_pos.y - pos.y, previous_pos.x - pos.x)
                    offset_pos = Vec2.from_angle(a)
                    offset_pos += Vec2(0, i)
                    offset_pos = offset_pos.rotated(a)
                    offset_pos += pos
                    curve_vertex(offset_pos.x, offset_pos.y)
            end_shape()
            i += density

density = 2.5


class Model:
    def __init__(self):
        self.shapes = []
        self.shape_height = 64
        self.shape_color = color(0.0)
        self.smoothness = 0

        self.new_shape = None


def setup():
    size(800, 800)
    no_fill()
    return Model()


def draw(m):
    background(1.0)

    for shape in m.shapes:
        shape.draw()

    if m.new_shape:
        m.new_shape.h = m.shape_height
        m.new_shape.c = m.shape_color
        m.new_shape.add_pos(mouse_x, mouse_y, m.smoothness)
        m.new_shape.draw()


def mouse_pressed(m):
    m.new_shape = Shape(m.shape_height, m.shape_color)
    m.new_shape.add_pos(mouse_x, mouse_y, m.smoothness)


def mouse_released(m):
    m.shapes.append(m.new_shape)
    m.new_shape = None


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        m.shape_color = color(1.0, 0.0, 0.0)
    if key == "2":
        m.shape_color = color(0.0, 1.0, 0.0)
    if key == "3":
        m.shape_color = color(0.0, 0.0, 1.0)
    if key == "4":
        m.shape_color = color(0.0)

    if key == " ":
        m.shapes = []
        redraw()

    if key_code == RIGHT_ARROW:
        m.smoothness += density
    if key_code == LEFT_ARROW:
        m.smoothness -= density

    if key_code == UP_ARROW:
        m.shape_height += density
    if key_code == DOWN_ARROW:
        m.shape_height -= density


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
