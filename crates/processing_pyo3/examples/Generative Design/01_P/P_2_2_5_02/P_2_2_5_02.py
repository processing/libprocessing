# P_2_2_5_02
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

# pack as many cirlces as possible together
#
# MOUSE
# press + position x/y : move area of interest
#
# KEYS
# 1                    : show/hide svg modules
# 2                    : show/hide lines
# 3                    : show/hide circles
# arrow up/down        : resize area of interest
# f                    : freeze process. on/off
# s                    : save png
from datetime import datetime

from processing_py import *

max_count = 5000  # max count of the cirlces

min_radius = 3
max_radius = 50


class Model:
    def __init__(self):
        self.freeze = False

        self.current_count = 1
        self.x = [0.0] * max_count
        self.y = [0.0] * max_count
        self.r = [0.0] * max_count  # radius
        self.closest_index = [0] * max_count  # index

        # first circle
        self.x[0] = 200
        self.y[0] = 100
        self.r[0] = 50
        self.closest_index[0] = 0

        # mouse and arrow up/down interaction
        self.mouse_rect = 30

        # svg vector import
        self.module1 = load_svg("data/01.svg").geometry()
        self.module2 = load_svg("data/02.svg").geometry()

        # style selector, hotkeys 1,2,3
        self.show_svg = True
        self.show_line = False
        self.show_circle = False


def setup():
    size(800, 800)
    no_fill()
    cursor(CROSS)
    return Model()


def draw(m):
    x = m.x
    y = m.y
    r = m.r
    closest_index = m.closest_index
    ellipse_mode(CENTER)
    background(1.0)

    for j in range(40):
        # create a random position
        tx = random(0 + max_radius, width - max_radius)
        ty = random(0 + max_radius, height - max_radius)
        tr = min_radius

        # create a random position according to mouse position
        if mouse_is_pressed == True:
            tx = random(mouse_x - m.mouse_rect / 2, mouse_x + m.mouse_rect / 2)
            ty = random(mouse_y - m.mouse_rect / 2, mouse_y + m.mouse_rect / 2)
            tr = 1

        insection = True
        # find a pos with no intersection with others circles
        for i in range(m.current_count):
            d = dist(tx, ty, x[i], y[i])
            # print(d)
            if d >= (tr + r[i]):
                insection = False
            else:
                insection = True
                break

        # stop process by pressing hotkey 'F'
        if m.freeze:
            insection = True

        # no intection ... add a new circle
        if insection == False:
            # get closest neighbour and closest possible radius
            t_radius = width
            for i in range(m.current_count):
                d = dist(tx, ty, x[i], y[i])
                if t_radius > d - r[i]:
                    t_radius = d - r[i]
                    closest_index[m.current_count] = i

            if t_radius > max_radius:
                t_radius = max_radius

            x[m.current_count] = tx
            y[m.current_count] = ty
            r[m.current_count] = t_radius
            m.current_count += 1

    # draw them
    for i in range(m.current_count):
        push_matrix()
        translate(x[i], y[i])
        # we abuse radius as random angle :)
        rotate(radians(r[i]))

        if m.show_svg:
            # draw SVGs
            fill(255)
            if r[i] == max_radius:
                draw_geometry(m.module1, -r[i], -r[i], r[i] * 2, r[i] * 2)
            else:
                draw_geometry(m.module2, -r[i], -r[i], r[i] * 2, r[i] * 2)
            no_fill()
        if m.show_circle:
            # draw circles
            stroke(0.0)
            stroke_weight(1.5)
            ellipse(0, 0, r[i] * 2, r[i] * 2)
        pop_matrix()

        if m.show_line:
            # draw connection-lines to the nearest neighbour
            stroke(150 / 255)
            stroke_weight(1)
            n = closest_index[i]
            line(x[i], y[i], x[n], y[n])

    # visualize the random range of the new positions
    if mouse_is_pressed == True:
        stroke(1.0, 200 / 255, 0.0)
        stroke_weight(2)
        rect(mouse_x - m.mouse_rect / 2, mouse_y - m.mouse_rect / 2, m.mouse_rect, m.mouse_rect)

    if m.current_count >= max_count:
        no_loop()


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    # freeze process, toggle on/off
    if key == "f" or key == "F":
        m.freeze = not m.freeze

    # skin style, toggle on/off
    if key == "1":
        m.show_svg = not m.show_svg
    if key == "2":
        m.show_line = not m.show_line
    if key == "3":
        m.show_circle = not m.show_circle


def key_pressed(m):
    # mouse_rect ctrls arrowkeys up/down
    if key_code == UP_ARROW:
        m.mouse_rect += 4
    if key_code == DOWN_ARROW:
        m.mouse_rect -= 4


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
