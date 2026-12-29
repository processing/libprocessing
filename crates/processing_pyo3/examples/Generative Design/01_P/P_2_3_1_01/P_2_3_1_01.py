# P_2_3_1_01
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

# draw tool. draw with a rotating line.
#
# MOUSE
# drag                : draw
#
# KEYS
# 1-4                 : switch default colors
# del, backspace      : clear screen
# d                   : reverse direction and mirrow angle
# space               : new random color
# arrow left          : rotaion speed -
# arrow right         : rotaion speed +
# arrow up            : line length +
# arrow down          : line length -
# s                   : save png
from datetime import datetime

from processing_py import *


class Model:
    def __init__(self):
        self.col = color(181 / 255, 157 / 255, 0.0, 100 / 255)
        self.line_length = 0
        self.angle = 0
        self.angle_speed = 1.0


def setup():
    # use full screen size
    size(display_width, display_height)
    background(1.0)
    cursor(CROSS)
    return Model()


def draw(m):
    if mouse_is_pressed:
        push_matrix()
        stroke_weight(1.0)
        no_fill()
        stroke(m.col)
        translate(mouse_x, mouse_y)
        rotate(radians(m.angle))
        line(0, 0, m.line_length, 0)
        pop_matrix()

        m.angle += m.angle_speed


def mouse_pressed(m):
    # create a new random line length
    m.line_length = random(70, 200)


def key_released(m):
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    # reverse direction and mirrow angle
    if key == "d" or key == "D":
        m.angle = m.angle + 180
        m.angle_speed = m.angle_speed * -1

    # r g b alpha
    if key == " ":
        m.col = color(random(1.0), random(1.0), random(1.0), random(80 / 255, 150 / 255))

    # default colors from 1 to 4
    if key == "1":
        m.col = color(181 / 255, 157 / 255, 0.0, 100 / 255)
    if key == "2":
        m.col = color(0.0, 130 / 255, 164 / 255, 100 / 255)
    if key == "3":
        m.col = color(87 / 255, 35 / 255, 129 / 255, 100 / 255)
    if key == "4":
        m.col = color(197 / 255, 0.0, 123 / 255, 100 / 255)


def key_pressed(m):
    if key_code == UP_ARROW:
        m.line_length += 5
    if key_code == DOWN_ARROW:
        m.line_length -= 5
    if key_code == LEFT_ARROW:
        m.angle_speed -= 0.5
    if key_code == RIGHT_ARROW:
        m.angle_speed += 0.5


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
