# P_2_3_3_01_TABLET_TOOL
# drawItem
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

# this sketch does more less the same like P_2_3_3_01_TABLET.pde ...
# but it shows how to implement an undo feature. not really for beginners.
#
# The generativedesign Tablet of the original is replaced by a small class
# that reads the mouse and reports a constant pressure.
#
# MOUSE
# drag                : draw with text
#
# TABLET
# pressure            : textsize
#
# KEYS
# del, backspace      : clear screen
# shift               : limit drawing direction
# z                   : undo last action
# u                   : show underlay picture
# arrow up            : angle distortion +
# arrow down          : angle distortion -
# s                   : save png
from datetime import datetime

from processing_py import *


class Tablet:
    # the mouse has no pressure, so a constant value is reported
    def get_pressure(self):
        return 0.5


class DrawItem:
    def __init__(self):
        self.x = 0
        self.y = 0
        self.angle = 0
        self.font_size = 0
        self.letter = " "

    def draw(self, font):
        push_matrix()
        translate(self.x, self.y)
        rotate(self.angle)
        text_font(font)
        text_size(self.font_size)
        text_align(LEFT)
        fill(0.0)
        text(self.letter, 0, 0)
        pop_matrix()

letters = "Sie hören nicht die folgenden Gesänge, Die Seelen, denen ich die ersten sang, Zerstoben ist das freundliche Gedränge, Verklungen ach! der erste Wiederklang."
font_size_min = 5

image_alpha = 100 / 255


class Model:
    def __init__(self):
        self.tablet = Tablet()

        self.x = 0
        self.y = 0

        # font = create_font("Arial")
        self.font = create_font("ArnhemFineTT-Normal")
        self.angle_distortion = 0.0

        self.counter = 0

        self.draw_items = []
        self.undo_index = 0

        self.show_undelay = False
        # load an image in background
        self.img = load_image("data/underlay.png")

        # click_pos_x = 0
        # click_pos_y = 0


def setup():
    # use fullscreen size
    size(display_width, display_height)
    background(1.0)

    m = Model()
    text_font(m.font)
    text_size(font_size_min)
    cursor(CROSS)
    return m


def draw(m):
    if mouse_is_pressed:
        # gamma values optimized for wacom intuos 3
        pressure = gamma(m.tablet.get_pressure() * 1.1, 2.5)

        d = dist(m.x, m.y, mouse_x, mouse_y)
        new_font_size = font_size_min + 200 * pressure
        text_font(m.font)
        text_size(new_font_size)
        new_letter = letters[m.counter]
        step_size = text_width(new_letter)

        angle = atan2(mouse_y - m.y, mouse_x - m.x)

        if key_is_pressed and key_code == SHIFT:
            angle = round(8 * angle / TWO_PI)
            if angle % 2 == 0:
                angle = angle * TWO_PI / 8
            else:
                d = 0

        if d > step_size:
            angle += random(m.angle_distortion)

            drw = DrawItem()
            drw.angle = angle
            drw.x = m.x
            drw.y = m.y
            drw.letter = new_letter
            drw.font_size = new_font_size
            drw.draw(m.font)
            m.draw_items.append(drw)

            m.counter += 1
            if m.counter > len(letters) - 1:
                m.counter = 0

            m.x = m.x + cos(angle) * step_size
            m.y = m.y + sin(angle) * step_size


def mouse_pressed(m):
    m.undo_index = len(m.draw_items)
    m.x = mouse_x
    m.y = mouse_y

    # remember click position
    # click_pos_x = mouse_x
    # click_pos_y = mouse_y


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)
        m.draw_items = []
        m.undo_index = 0
    if key == "u" or key == "U":
        m.show_undelay = not m.show_undelay
    if m.show_undelay:
        background(1.0)
        re_draw_all_draw_items(m)
        tint(1.0, image_alpha)
        image(m.img, 0, 0)
    else:
        re_draw_all_draw_items(m)

    if key == "z" or key == "Z":
        m.undo_index = undo_draw_items(m.draw_items, m.undo_index)
        re_draw_all_draw_items(m)


def key_pressed(m):
    # angle_distortion ctrls arrowkeys up/down
    if key_code == UP_ARROW:
        m.angle_distortion += 0.1
    if key_code == DOWN_ARROW:
        m.angle_distortion -= 0.1


# gamma ramp, non linaer mapping ...
def gamma(the_value, the_gamma):
    return pow(the_value, the_gamma)


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


def re_draw_all_draw_items(m):
    background(1.0)
    for i in range(len(m.draw_items)):
        tmp = m.draw_items[i]
        tmp.draw(m.font)


def undo_draw_items(draw_items, the_undo_index):
    the_undo_index -= 1
    if len(draw_items) > 0 and the_undo_index >= 0:
        for i in range(len(draw_items) - 1, the_undo_index, -1):
            draw_items.pop(i)
    return the_undo_index


run()
