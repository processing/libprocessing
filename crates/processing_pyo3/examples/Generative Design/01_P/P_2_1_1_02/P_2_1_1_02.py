# P_2_1_1_02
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

# changing strokeweight on diagonals in a grid with colors
#
# MOUSE
# position x          : left diagonal strokeweight
# position y          : right diagonal strokeweight
# left click          : new random layout
#
# KEYS
# s                   : save png
# 1                   : round strokecap
# 2                   : square strokecap
# 3                   : project strokecap
# 4                   : color left diagonal
# 5                   : color right diagonal
# 6                   : transparency left diagonal
# 7                   : transparency right diagonal
# 0                   : default
from datetime import datetime

from processing_py import *

tile_count = 20


class Model:
    def __init__(self):
        self.color_left = color(197 / 255, 0.0, 123 / 255)
        self.color_right = color(87 / 255, 35 / 255, 129 / 255)

        self.alpha_left = 100
        self.alpha_right = 100

        self.act_random_seed = 0
        self.act_stroke_cap = ROUND


def setup():
    size(600, 600)
    return Model()


def draw(m):
    background(1.0)
    no_fill()
    stroke_cap(m.act_stroke_cap)

    random_seed(m.act_random_seed)

    for grid_y in range(tile_count):
        for grid_x in range(tile_count):
            pos_x = width // tile_count * grid_x
            pos_y = height // tile_count * grid_y

            toggle = int(random(0, 2))

            if toggle == 0:
                stroke(m.color_left.with_alpha(m.alpha_left / 100))
                stroke_weight(mouse_x // 10)
                line(pos_x, pos_y, pos_x + width // tile_count, pos_y + height // tile_count)
            if toggle == 1:
                stroke(m.color_right.with_alpha(m.alpha_right / 100))
                stroke_weight(mouse_y // 10)
                line(pos_x, pos_y + width // tile_count, pos_x + height // tile_count, pos_y)


def mouse_pressed(m):
    m.act_random_seed = int(random(100000))


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        m.act_stroke_cap = ROUND
    if key == "2":
        m.act_stroke_cap = SQUARE
    if key == "3":
        m.act_stroke_cap = PROJECT

    if key == "4":
        if m.color_left == color(0.0):
            m.color_left = hsva(323, 1.0, 0.77)
        else:
            m.color_left = color(0.0)
    if key == "5":
        if m.color_right == color(0.0):
            m.color_right = hsva(273, 0.73, 0.51)
        else:
            m.color_right = color(0.0)

    if key == "6":
        if m.alpha_left == 100:
            m.alpha_left = 50
        else:
            m.alpha_left = 100
    if key == "7":
        if m.alpha_right == 100:
            m.alpha_right = 50
        else:
            m.alpha_right = 100

    if key == "0":
        m.act_stroke_cap = ROUND
        m.color_left = color(0.0)
        m.color_right = color(0.0)
        m.alpha_left = 100
        m.alpha_right = 100


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
