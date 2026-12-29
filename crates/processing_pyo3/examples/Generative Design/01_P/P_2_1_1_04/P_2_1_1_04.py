# P_2_1_1_04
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

# shapes in a grid, that are always facing the mouse
#
# MOUSE
# position x/y        : position to face
#
# KEYS
# 1-7                 : choose shapes
# arrow up/down       : scale of shapes
# arrow left/right    : additional rotation of shapes
# c                   : toggle. color mode
# d                   : toggle. size depending on distance
# g                   : toggle. grid resolution
# s                   : save png
from datetime import datetime

from processing_py import *

shape_color = color(0.0, 130 / 255, 164 / 255)


class Model:
    def __init__(self):
        self.current_shape = None
        self.plain_shape = None

        self.tile_count = 10
        self.tile_width = width / float(self.tile_count)
        self.tile_height = height / float(self.tile_count)
        self.shape_size = 50
        self.shape_angle = 0
        self.max_dist = sqrt(sq(width) + sq(height))

        self.fill_mode = 0
        self.size_mode = 0


def setup():
    size(600, 600)
    background(1.0)

    m = Model()
    load_module(m, "data/module_1.svg")
    return m


def load_module(m, path):
    doc = load_svg(path)
    m.current_shape = doc.geometry()
    # a second copy without the colors in the SVG
    m.plain_shape = doc.geometry()
    m.plain_shape.clear_colors()


def draw(m):
    background(1.0)

    for grid_y in range(m.tile_count):
        for grid_x in range(m.tile_count):
            pos_x = m.tile_width * grid_x + m.tile_width / 2
            pos_y = m.tile_height * grid_y + m.tile_width / 2

            # calculate angle between mouse position and actual position of the shape
            angle = atan2(mouse_y - pos_y, mouse_x - pos_x) + radians(m.shape_angle)

            if m.size_mode == 0:
                new_shape_size = m.shape_size
            if m.size_mode == 1:
                new_shape_size = m.shape_size * 1.5 - remap(dist(mouse_x, mouse_y, pos_x, pos_y), 0, 500, 5, m.shape_size)
            if m.size_mode == 2:
                new_shape_size = remap(dist(mouse_x, mouse_y, pos_x, pos_y), 0, 500, 5, m.shape_size)

            if m.fill_mode == 0:
                module = m.current_shape
                fill(255)
            if m.fill_mode == 1:
                module = m.plain_shape
                fill(shape_color)
            if m.fill_mode == 2:
                module = m.plain_shape
                a = remap(dist(mouse_x, mouse_y, pos_x, pos_y), 0, m.max_dist, 1.0, 0.0)
                fill(shape_color.with_alpha(a))
            if m.fill_mode == 3:
                module = m.plain_shape
                a = remap(dist(mouse_x, mouse_y, pos_x, pos_y), 0, m.max_dist, 0.0, 1.0)
                fill(shape_color.with_alpha(a))

            push_matrix()
            translate(pos_x, pos_y)
            rotate(angle)

            no_stroke()
            draw_geometry(module, -new_shape_size / 2, -new_shape_size / 2, new_shape_size, new_shape_size)
            pop_matrix()


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key == "c" or key == "C":
        m.fill_mode = (m.fill_mode + 1) % 4
    if key == "d" or key == "D":
        m.size_mode = (m.size_mode + 1) % 3

    if key == "g" or key == "G":
        m.tile_count = m.tile_count + 5
        if m.tile_count > 20:
            m.tile_count = 10
        m.tile_width = width / float(m.tile_count)
        m.tile_height = height / float(m.tile_count)

    if key == "1":
        load_module(m, "data/module_1.svg")
    if key == "2":
        load_module(m, "data/module_2.svg")
    if key == "3":
        load_module(m, "data/module_3.svg")
    if key == "4":
        load_module(m, "data/module_4.svg")
    if key == "5":
        load_module(m, "data/module_5.svg")
    if key == "6":
        load_module(m, "data/module_6.svg")
    if key == "7":
        load_module(m, "data/module_7.svg")

    if key_code == UP_ARROW:
        m.shape_size += 5
    if key_code == DOWN_ARROW:
        m.shape_size = max(m.shape_size - 5, 5)
    if key_code == LEFT_ARROW:
        m.shape_angle -= 5
    if key_code == RIGHT_ARROW:
        m.shape_angle += 5


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
