# P_3_1_3_03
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

# analysing and sorting the letters of a text
# drawing the letters frequency with lines and ellipses
#
# MOUSE
# position x          : random angle
# position y          : line length, size of ellipses, tracking
#
# KEYS
# 1                   : toggle alpha mode
# 2                   : toggle drawing of lines
# 3                   : toggle drawing of ellipses
# 4                   : toggle drawing of text
# s                   : save png
import os
from datetime import datetime

from processing_py import *

alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÜß,.;:!? "

tracking = 29


class Model:
    def __init__(self):
        # open() resolves against the cwd, so build the path from this file
        path = os.path.join(os.path.dirname(__file__), "data", "faust_kurz.txt")
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.joined_text = " ".join(lines)

        self.counters = [0] * len(alphabet)

        self.font = create_font("Courier")

        self.act_random_seed = 0

        self.draw_alpha = True
        self.draw_lines = True
        self.draw_ellipses = True
        self.draw_text = False


def setup():
    size(1400, 800)
    model = Model()

    count_characters(model)
    return model


def draw(model):
    text_font(model.font)
    background(1.0)
    no_stroke()
    text_size(20)

    pos_x = 80
    pos_y = 300
    random_seed(model.act_random_seed)

    # ------ draw lines and ellipses ------
    for i in range(len(model.joined_text)):
        # again, find the index of the current letter in the alphabet
        s = model.joined_text[i].upper()
        uppercase_char = s[0]
        index = alphabet.find(uppercase_char)
        if index < 0:
            continue

        # ------ calculate parameters ------
        char_alpha = 100
        if model.draw_alpha:
            char_alpha = model.counters[index]

        my = remap(mouse_y, 50, height - 50, 0, 1)
        my = constrain(my, 0, 1)
        char_size = model.counters[index] * my * 3

        mx = remap(mouse_x, 50, width - 50, 0, 1)
        mx = constrain(mx, 0, 1)
        line_length = char_size
        line_angle = random(-PI, PI) * mx - HALF_PI
        new_pos_x = line_length * cos(line_angle)
        new_pos_y = line_length * sin(line_angle)

        # ------ draw elements ------
        push_matrix()
        translate(pos_x, pos_y)
        stroke(hsva(273, 0.73, 0.51, char_alpha / 100))
        if model.draw_lines:
            line(0, 0, new_pos_x, new_pos_y)
        no_stroke()
        fill(hsva(52, 1.0, 0.71, char_alpha / 100))
        if model.draw_ellipses:
            ellipse(0, 0, char_size / 10, char_size / 10)
        pop_matrix()

        pos_x = int(pos_x + text_width(model.joined_text[i]))
        if pos_x >= width - 200 and uppercase_char == " ":
            pos_y += int(tracking * my + 30)
            pos_x = 80

    # ------ draw letters ------
    if model.draw_text:
        pos_x = 80
        pos_y = 300
        random_seed(model.act_random_seed)

        for i in range(len(model.joined_text)):
            # again, find the index of the current letter in the alphabet
            s = model.joined_text[i].upper()
            uppercase_char = s[0]
            index = alphabet.find(uppercase_char)
            if index < 0:
                continue

            # ------ calculate parameters ------
            char_alpha = 100
            if model.draw_alpha:
                char_alpha = model.counters[index]

            my = remap(mouse_y, 50, height - 50, 0, 1)
            my = constrain(my, 0, 1)
            char_size = model.counters[index] * my * 3

            mx = remap(mouse_x, 50, width - 50, 0, 1)
            mx = constrain(mx, 0, 1)
            line_length = char_size
            line_angle = random(-PI, PI) * mx - HALF_PI
            new_pos_x = line_length * cos(line_angle)
            new_pos_y = line_length * sin(line_angle)

            # ------ draw elements ------
            push_matrix()
            translate(pos_x, pos_y)
            fill(0.0, char_alpha / 100)
            text(model.joined_text[i], new_pos_x, new_pos_y)
            pop_matrix()

            pos_x = int(pos_x + text_width(model.joined_text[i]))
            if pos_x >= width - 200 and uppercase_char == " ":
                pos_y += int(tracking * my + 30)
                pos_x = 80


def count_characters(model):
    for i in range(len(model.joined_text)):
        # get one char from the text and turn it to uppercase
        s = model.joined_text[i].upper()
        # take the first char of the result
        uppercase_char = s[0]
        # get the position of this char inside the alphabet string
        index = alphabet.find(uppercase_char)
        # increase the respective counter
        if index >= 0:
            model.counters[index] += 1


def mouse_pressed(model):
    model.act_random_seed = int(random(100000))


def key_released(model):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "1":
        model.draw_alpha = not model.draw_alpha
    if key == "2":
        model.draw_lines = not model.draw_lines
    if key == "3":
        model.draw_ellipses = not model.draw_ellipses
    if key == "4":
        model.draw_text = not model.draw_text


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
