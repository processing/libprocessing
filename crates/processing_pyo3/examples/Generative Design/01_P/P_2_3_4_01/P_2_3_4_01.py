# P_2_3_4_01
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

# draw tool. shows how to draw with dynamic elements.
#
# MOUSE
# drag                : draw
#
# KEYS
# 1-9                 : switch module
# del, backspace      : clear screen
# arrow up            : module size +
# arrow down          : module size -
# arrow left          : step size -
# arrow right         : step size +
# s                   : save png
from datetime import datetime

from processing_py import *


class Model:
    def __init__(self):
        self.x = mouse_x
        self.y = mouse_y
        self.step_size = 5.0
        self.module_size = 25

        self.line_module = load_svg("data/01.svg").geometry()


def setup():
    # use full screen size
    size(display_width, display_height)
    background(1.0)
    cursor(CROSS)

    # # load an image in background
    # img = load_image(select_input("select a background image"))
    # image(img, 0, 0, width, height)

    return Model()


def draw(m):
    if mouse_is_pressed:
        d = dist(m.x, m.y, mouse_x, mouse_y)

        if d > m.step_size:
            angle = atan2(mouse_y - m.y, mouse_x - m.x)

            push_matrix()
            translate(mouse_x, mouse_y)
            rotate(angle + PI)
            fill(255)
            draw_geometry(m.line_module, 0, 0, d, m.module_size)
            pop_matrix()

            m.x = m.x + cos(angle) * m.step_size
            m.y = m.y + sin(angle) * m.step_size


def mouse_pressed(m):
    m.x = mouse_x
    m.y = mouse_y


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)

    # load svg for line module
    if key == "1":
        m.line_module = load_svg("data/01.svg").geometry()
    if key == "2":
        m.line_module = load_svg("data/02.svg").geometry()
    if key == "3":
        m.line_module = load_svg("data/03.svg").geometry()
    if key == "4":
        m.line_module = load_svg("data/04.svg").geometry()
    if key == "5":
        m.line_module = load_svg("data/05.svg").geometry()
    if key == "6":
        m.line_module = load_svg("data/06.svg").geometry()
    if key == "7":
        m.line_module = load_svg("data/07.svg").geometry()
    if key == "8":
        m.line_module = load_svg("data/08.svg").geometry()
    if key == "9":
        m.line_module = load_svg("data/09.svg").geometry()


def key_pressed(m):
    if key_code == UP_ARROW or key_code == DOWN_ARROW or key_code == LEFT_ARROW or key_code == RIGHT_ARROW:
        # module_size ctrls arrowkeys up/down
        if key_code == UP_ARROW:
            m.module_size += 5
        if key_code == DOWN_ARROW:
            m.module_size -= 5
        # step_size ctrls arrowkeys left/right
        m.step_size = max(m.step_size, 0.5)
        if key_code == LEFT_ARROW:
            m.step_size -= 0.5
        if key_code == RIGHT_ARROW:
            m.step_size += 0.5
        print("module_size: " + str(m.module_size) + "  step_size: " + str(m.step_size))


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
