# P_3_1_3_02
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
# connecting subsequent letters with lines
#
# MOUSE
# position x          : interpolate between normal text and sorted position
#
# KEYS
# 1                   : toggle lines on/off
# 2                   : toggle text on/off
# 3                   : switch all letters off
# 4                   : switch all letters on
# a-z                 : switch letter on/off
# ctrl                : save png
import os
from datetime import datetime

from processing_py import *

alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÜß,.;:!? "

char_size = 0.0
char_color = 0


class Model:
    def __init__(self):
        # open() resolves against the cwd, so build the path from this file
        path = os.path.join(os.path.dirname(__file__), "data", "faust_kurz.txt")
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()  # load the text to analyse
        self.joined_text = " ".join(lines)

        self.counters = [0] * len(alphabet)

        self.font = create_font("Courier")

        self.draw_letters = [True] * len(alphabet)

        self.draw_lines = False
        self.draw_text = True


def setup():
    size(1200, 800)
    model = Model()

    count_characters(model)
    return model


def draw(model):
    text_font(model.font)
    background(1.0)
    no_stroke()

    pos_x = 20
    pos_y = 200
    old_x = 0
    old_y = 0

    # go through all characters in the text to draw them
    for i in range(len(model.joined_text)):
        # again, find the index of the current letter in the alphabet
        s = model.joined_text[i].upper()
        uppercase_char = s[0]
        index = alphabet.find(uppercase_char)
        if index < 0:
            continue

        fill(0.34, 0.14, 0.51)
        text_size(18)

        sort_y = index * 20 + 40
        m = remap(mouse_x, 50, width - 50, 0, 1)
        m = constrain(m, 0, 1)
        inter_y = lerp(pos_y, sort_y, m)

        if model.draw_letters[index]:
            if model.draw_lines:
                if old_x != 0 and old_y != 0:
                    stroke(0.71, 0.62, 0.0, 0.39)
                    line(old_x, old_y, pos_x, inter_y)
                old_x = pos_x
                old_y = inter_y

            if model.draw_text:
                text(model.joined_text[i], pos_x, inter_y)
        else:
            old_x = 0
            old_y = 0

        pos_x = int(pos_x + text_width(model.joined_text[i]))
        if pos_x >= width - 200 and uppercase_char == " ":
            pos_y += 40
            pos_x = 20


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


def key_released(model):
    if key_code == CONTROL:
        save_frame(timestamp() + "_##.png")

    if key == "1":
        model.draw_lines = not model.draw_lines
    if key == "2":
        model.draw_text = not model.draw_text

    if key == "3":
        for i in range(len(alphabet)):
            model.draw_letters[i] = False
    if key == "4":
        model.draw_text = True
        for i in range(len(alphabet)):
            model.draw_letters[i] = True
    if key is not None:
        s = key.upper()
        uppercase_key = s[0]
        index = alphabet.find(uppercase_key)
        if index >= 0:
            model.draw_letters[index] = not model.draw_letters[index]


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
