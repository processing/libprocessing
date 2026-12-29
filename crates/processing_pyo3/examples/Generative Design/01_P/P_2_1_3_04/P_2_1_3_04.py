# P_2_1_3_04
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

# changing positions of stapled circles in a grid
#
# MOUSE
# position x          : module detail
# position y          : module parameter
#
# KEYS
# 1-3                 : draw mode
# arrow left/right    : number of tiles horizontally
# arrow up/down       : number of tiles vertically
# s                   : save png
from datetime import datetime

from processing_py import *


class Model:
    def __init__(self):
        self.tile_count_x = 6
        self.tile_count_y = 6

        self.draw_mode = 1


def setup():
    size(550, 550)
    return Model()


def draw(m):
    rect_mode(CENTER)
    stroke(0.0)
    no_fill()
    background(1.0)

    count = int(mouse_x) // 10 + 10
    para = mouse_y / height

    for grid_y in range(m.tile_count_y + 1):
        for grid_x in range(m.tile_count_x + 1):
            tile_width = width / m.tile_count_x
            tile_height = height / m.tile_count_y
            pos_x = tile_width * grid_x + tile_width / 2
            pos_y = tile_height * grid_y + tile_height / 2

            push_matrix()
            translate(pos_x, pos_y)

            # switch between modules
            if m.draw_mode == 1:
                for i in range(count):
                    rect(0, 0, tile_width, tile_height)
                    scale(1 - 3.0 / count)
                    rotate(para * 0.1)

            elif m.draw_mode == 2:
                for i in range(count):
                    no_stroke()
                    color_mode(HSB)
                    gradient = lerp_color(color(0.0), hsva(52, 1.0, 0.71), i / count)
                    color_mode(RGB)
                    fill(gradient.with_alpha(i / count * 200 / 255))
                    rotate(PI / 4)
                    rect(0, 0, tile_width, tile_height)
                    scale(1 - 3.0 / count)
                    rotate(para * 1.5)

            elif m.draw_mode == 3:
                for i in range(count):
                    no_stroke()
                    gradient = lerp_color(color(0.0, 130 / 255, 164 / 255), color(1.0), i / count)
                    fill(gradient.with_alpha(170 / 255))

                    push_matrix()
                    translate(4 * i, 0)
                    ellipse(0, 0, tile_width / 4, tile_height / 4)
                    pop_matrix()

                    push_matrix()
                    translate(-4 * i, 0)
                    ellipse(0, 0, tile_width / 4, tile_height / 4)
                    pop_matrix()

                    scale(1 - 1.5 / count)
                    rotate(para * 1.5)

            pop_matrix()


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        m.draw_mode = 1
    if key == "2":
        m.draw_mode = 2
    if key == "3":
        m.draw_mode = 3

    if key_code == DOWN_ARROW:
        m.tile_count_y = max(m.tile_count_y - 1, 1)
    if key_code == UP_ARROW:
        m.tile_count_y += 1
    if key_code == LEFT_ARROW:
        m.tile_count_x = max(m.tile_count_x - 1, 1)
    if key_code == RIGHT_ARROW:
        m.tile_count_x += 1


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
