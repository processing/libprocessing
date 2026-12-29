# P_4_3_2_01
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

# pixel mapping. each pixel is translated into a new element (letter)
#
# KEYS
# 1                 : toogle font size mode (dynamic/static)
# 2                 : toogle font color mode (color/b&w)
# arrow up/down     : maximal fontsize +/-
# arrow right/left  : minimal fontsize +/-
# s                 : save png
from datetime import datetime

from processing_py import *

input_text = "Ihr naht euch wieder, schwankende Gestalten, Die früh sich einst dem trüben Blick gezeigt. Versuch ich wohl, euch diesmal festzuhalten? Fühl ich mein Herz noch jenem Wahn geneigt? Ihr drängt euch zu! nun gut, so mögt ihr walten, Wie ihr aus Dunst und Nebel um mich steigt; Mein Busen fühlt sich jugendlich erschüttert Vom Zauberhauch, der euren Zug umwittert. Ihr bringt mit euch die Bilder froher Tage, Und manche liebe Schatten steigen auf; Gleich einer alten, halbverklungnen Sage Kommt erste Lieb und Freundschaft mit herauf; Der Schmerz wird neu, es wiederholt die Klage."
spacing = 12  # line height
kerning = 0.5  # between letters


class Model:
    def __init__(self):
        self.font_size_max = 20
        self.font_size_min = 10

        self.font_size_static = False
        self.black_and_white = False

        self.font = create_font("Times")

        self.img = load_image("data/pic.png")
        print(str(self.img.width) + " x " + str(self.img.height))


def setup():
    size(533, 769)
    return Model()


def draw(m):
    background(1.0)
    text_align(LEFT)
    # text_align(LEFT, CENTER)  # also nice!

    x = 0
    y = 10
    counter = 0

    while y < height:
        # translate position (display) to position (image)
        img_x = int(remap(x, 0, width, 0, m.img.width))
        img_y = int(remap(y, 0, height, 0, m.img.height))
        # get current color
        c = m.img.pixels[img_y * m.img.width + img_x]
        greyscale = round(red(c) * 255 * 0.222 + green(c) * 255 * 0.707 + blue(c) * 255 * 0.071)

        push_matrix()
        translate(x, y)

        if m.font_size_static:
            text_font(m.font)
            text_size(m.font_size_max)
            if m.black_and_white:
                fill(greyscale / 255)
            else:
                fill(c)
        else:
            # greyscale to fontsize
            font_size = remap(greyscale, 0, 255, m.font_size_max, m.font_size_min)
            font_size = max(font_size, 1)
            text_font(m.font)
            text_size(font_size)
            if m.black_and_white:
                fill(0.0)
            else:
                fill(c)

        letter = input_text[counter]
        text(letter, 0, 0)
        letter_width = text_width(letter) + kerning
        # for the next letter ... x + letter width
        x = x + letter_width  # update x-coordinate
        pop_matrix()

        # linebreaks
        if x + letter_width >= width:
            x = 0
            y = y + spacing  # add line height

        counter += 1
        if counter > len(input_text) - 1:
            counter = 0


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    # change render mode
    if key == "1":
        m.font_size_static = not m.font_size_static
    # change color stlye
    if key == "2":
        m.black_and_white = not m.black_and_white
    print("fontSizeMin: " + str(m.font_size_min) + "  fontSizeMax: " + str(m.font_size_max) + "   fontSizeStatic: " + str(m.font_size_static) + "   blackAndWhite: " + str(m.black_and_white))


def key_pressed(m):
    # change fontSizeMax with arrowkeys up/down
    if key_code == UP_ARROW:
        m.font_size_max += 2
    if key_code == DOWN_ARROW:
        m.font_size_max -= 2
    # change fontSizeMin with arrowkeys left/right
    if key_code == RIGHT_ARROW:
        m.font_size_min += 2
    if key_code == LEFT_ARROW:
        m.font_size_min -= 2

    # m.font_size_min = max(m.font_size_min, 2)
    # m.font_size_max = max(m.font_size_max, 2)


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
