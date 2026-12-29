# P_2_3_3_01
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
# drag                : draw with text
#
# KEYS
# del, backspace      : clear screen
# arrow up            : angle distortion +
# arrow down          : angle distortion -
# s                   : save png
from datetime import datetime

from processing_py import *

letters = "Sie hören nicht die folgenden Gesänge, Die Seelen, denen ich die ersten sang, Zerstoben ist das freundliche Gedränge, Verklungen ach! der erste Wiederklang."
font_size_min = 3


class Model:
    def __init__(self):
        self.x = mouse_x
        self.y = mouse_y

        self.font = create_font("American Typewriter")
        # font = create_font("ArnhemFineTT-Normal")
        self.angle_distortion = 0.0

        self.counter = 0


def setup():
    # use full screen size
    size(display_width, display_height)
    background(1.0)
    cursor(CROSS)

    m = Model()
    text_font(m.font)
    text_size(font_size_min)
    text_align(LEFT)
    fill(0.0)

    # # load an image in background
    # img = load_image(select_input("select a background image"))
    # image(img, 0, 0, width, height)

    return m


def draw(m):
    if mouse_is_pressed:
        d = dist(m.x, m.y, mouse_x, mouse_y)
        text_font(m.font)
        text_size(font_size_min + d / 2)
        new_letter = letters[m.counter]
        step_size = text_width(new_letter)

        if d > step_size:
            angle = atan2(mouse_y - m.y, mouse_x - m.x)

            push_matrix()
            translate(m.x, m.y)
            rotate(angle + random(m.angle_distortion))
            text(new_letter, 0, 0)
            pop_matrix()

            m.counter += 1
            if m.counter > len(letters) - 1:
                m.counter = 0

            m.x = m.x + cos(angle) * step_size
            m.y = m.y + sin(angle) * step_size


def mouse_pressed(m):
    m.x = mouse_x
    m.y = mouse_y


def key_released():
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)


def key_pressed(m):
    # angle_distortion ctrls arrowkeys up/down
    if key_code == UP_ARROW:
        m.angle_distortion += 0.1
    if key_code == DOWN_ARROW:
        m.angle_distortion -= 0.1


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
