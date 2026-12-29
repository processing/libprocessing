# P_3_1_2_02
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

# typewriter. uses input (text) as blueprint for a visual composition.
#
# MOUSE
# click + drag        : move canvas
#
# KEYS
# a-z                 : text input (keyboard)
# space               : random straight / small curve
# ,.!?                : curves
# :+-xz               : icons
# o                   : station with the last 7 typed letters as name
# a u                 : stop
# del, backspace      : remove last letter
# arrow up            : zoom canvas +
# arrow down          : zoom canvas -
# ctrl                : save png
from datetime import datetime

from processing_py import *

palette = [
    color(253 / 255, 195 / 255, 0.0), color(0.0), color(0.0, 158 / 255, 224 / 255), color(99 / 255, 33 / 255, 129 / 255),
    color(121 / 255, 156 / 255, 19 / 255), color(226 / 255, 0.0, 26 / 255), color(224 / 255, 134 / 255, 178 / 255)]


class Model:
    def __init__(self):
        self.save_png = False

        self.text_typed = "Was hier folgt ist Text! So asnt, und mag. Ich mag Text sehr."

        self.center_x = width // 2
        self.center_y = height // 2
        self.offset_x = 0
        self.offset_y = 0
        self.zoom = 0.75

        self.font = load_font("data/miso-bold.ttf")
        # self.font = create_font("Arial")

        self.shape_space = load_svg("data/space.svg").geometry()
        self.shape_space2 = load_svg("data/space2.svg").geometry()
        self.shape_period = load_svg("data/period.svg").geometry()
        self.shape_comma = load_svg("data/comma.svg").geometry()
        self.shape_exclamationmark = load_svg("data/exclamationmark.svg").geometry()
        self.shape_questionmark = load_svg("data/questionmark.svg").geometry()
        self.shape_return = load_svg("data/return.svg").geometry()
        self.icon1 = load_svg("data/icon1.svg").geometry()
        self.icon2 = load_svg("data/icon2.svg").geometry()
        self.icon3 = load_svg("data/icon3.svg").geometry()
        self.icon4 = load_svg("data/icon4.svg").geometry()
        self.icon5 = load_svg("data/icon5.svg").geometry()

        self.shape_space.clear_colors()
        self.shape_space2.clear_colors()
        self.shape_period.clear_colors()
        self.shape_comma.clear_colors()
        self.shape_exclamationmark.clear_colors()
        self.shape_questionmark.clear_colors()
        self.shape_return.clear_colors()


def setup():
    size(800, 600)
    # make window resizable
    window_resizable(True)

    cursor(HAND)
    return Model()


def draw(m):
    background(1.0)
    no_stroke()
    text_align(LEFT)

    if mouse_is_pressed:
        m.center_x = mouse_x - m.offset_x
        m.center_y = mouse_y - m.offset_y

    translate(m.center_x, m.center_y)
    scale(m.zoom)

    push_matrix()

    random_seed(0)

    act_color_index = 0
    fill(palette[act_color_index])
    rect(0, -25, 10, 35)

    for i in range(len(m.text_typed)):
        font_size = 25
        text_font(m.font)
        text_size(font_size)
        letter = m.text_typed[i]
        letter_width = text_width(letter)

        # ------ letter rule table ------
        if letter == " ":  # space
            # 60% noturn, 20% left, 20% right
            dir = floor(random(0, 5))
            if dir == 0:
                draw_geometry(m.shape_space, 0, 0)
                translate(1.9, 0)
                rotate(PI / 4)
            if dir == 1:
                draw_geometry(m.shape_space2, 0, 0)
                translate(13, -5)
                rotate(-PI / 4)

        elif letter == ",":
            draw_geometry(m.shape_comma, 0, 0)
            translate(34, 15)
            rotate(PI / 4)

        elif letter == ".":
            draw_geometry(m.shape_period, 0, 0)
            translate(56, -54)
            rotate(-PI / 2)

        elif letter == "!":
            draw_geometry(m.shape_exclamationmark, 0, 0)
            translate(42, -17.4)
            rotate(-PI / 4)

        elif letter == "?":
            draw_geometry(m.shape_questionmark, 0, 0)
            translate(42, -18)
            rotate(-PI / 4)

        elif letter == "\n":  # return
            # start a new line at a random position near the center
            rect(0, -25, 10, 35)
            pop_matrix()
            push_matrix()
            translate(random(-300, 300), random(-300, 300))
            rotate(floor(random(8)) * PI / 4)
            # choose nest color from the palette
            act_color_index = (act_color_index + 1) % len(palette)
            fill(palette[act_color_index])
            rect(0, -25, 10, 35)

        elif letter == "o":  # Station big
            rect(0, 0 - 15, letter_width + 1, 15)
            push_style()
            fill(0.0)
            station = m.text_typed[i - 10:i - 1]
            station = station.lower()
            station = station.replace(" ", "")
            station = station[0:1].upper() + station[1:len(station) - 1]
            text(station, -10, 40)

            ellipse(-5, -7, 33, 33)
            fill(1.0)
            ellipse(-5, -7, 25, 25)
            pop_style()
            translate(letter_width, 0)

        elif letter == "a":  # Station small left
            rect(0, 0 - 15, letter_width + 1, 25)
            rect(0, 0 - 15, letter_width + 1, 15)
            translate(letter_width, 0)

        elif letter == "u":  # Station small right
            rect(0, 0 - 25, letter_width + 1, 25)
            rect(0, 0 - 15, letter_width + 1, 15)
            translate(letter_width, 0)

        elif letter == ":":  # icon
            fill(255)
            draw_geometry(m.icon1, 0, -60, 30, 30)
            fill(palette[act_color_index])

        elif letter == "+":  # icon
            fill(255)
            draw_geometry(m.icon2, 0, -60, 35, 30)
            fill(palette[act_color_index])

        elif letter == "-":  # icon
            fill(255)
            draw_geometry(m.icon3, 0, -60, 30, 30)
            fill(palette[act_color_index])

        elif letter == "x":  # icon
            fill(255)
            draw_geometry(m.icon4, 0, -60, 30, 30)
            fill(palette[act_color_index])

        elif letter == "z":  # icon
            fill(255)
            draw_geometry(m.icon5, 0, -60, 30, 30)
            fill(palette[act_color_index])

        else:  # all others
            # text(letter, 0, 0)

            rect(0, 0 - 15, letter_width + 1, 15)
            translate(letter_width, 0)
            # rotate(-0.05)

    # blink cursor after text
    fill(0.78, 0.12, 0.16)
    if frame_count // 6 % 2 == 0:
        rect(0, 0, 15, 2)

    pop_matrix()

    if m.save_png:
        m.save_png = False
        save_frame(timestamp() + ".png")


def mouse_pressed(m):
    m.offset_x = mouse_x - m.center_x
    m.offset_y = mouse_y - m.center_y


def key_released(m):
    if key_code == CONTROL:
        m.save_png = True


def key_pressed(m):
    if key is not None:
        if key_code == DELETE or key_code == BACKSPACE:
            m.text_typed = m.text_typed[0:max(0, len(m.text_typed) - 1)]
        elif key_code == TAB:
            pass
        elif key_code == ENTER:
            # enable linebreaks
            m.text_typed += "\n"
        elif key_code == ESCAPE:
            pass
        else:
            m.text_typed += key

    # zoom
    if key_code == UP_ARROW:
        m.zoom += 0.05
    if key_code == DOWN_ARROW:
        m.zoom -= 0.05


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
