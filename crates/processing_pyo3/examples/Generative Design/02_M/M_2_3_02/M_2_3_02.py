# M_2_3_02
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

# draws a modulated lissajous curve
#
# MOUSE
# position x        : number of points
#
# KEYS
# d                 : draw mode
# 1/2               : frequency x -/+
# 3/4               : frequency y -/+
# arrow left/right  : phi -/+
# 7/8               : modulation frequency x -/+
# 9/0               : modulation frequency y -/+
# s                 : save png
from datetime import datetime

from processing_py import *

modulation_phi = 0


class Model:
    def __init__(self):
        self.freq_x = 1
        self.freq_y = 4
        self.phi = 60

        self.mod_freq_x = 2
        self.mod_freq_y = 1

        self.max_dist = sqrt(sq(width / 2 - 50) + sq(height / 2 - 50))

        self.draw_mode = 2


def setup():
    size(600, 600)
    stroke_cap(ROUND)
    return Model()


def draw(m):
    background(1.0)

    translate(width / 2, height / 2)

    point_count = int(mouse_x) * 2 + 200

    if m.draw_mode == 1:
        stroke(0.0)
        stroke_weight(1)

        begin_shape()
        for i in range(point_count + 1):
            angle = remap(i, 0, point_count, 0, TWO_PI)
            x = sin(angle * m.freq_x + radians(m.phi)) * cos(angle * m.mod_freq_x)
            y = sin(angle * m.freq_y) * cos(angle * m.mod_freq_y)
            x = x * (width / 2 - 50)
            y = y * (height / 2 - 50)
            vertex(x, y)
        end_shape()

    elif m.draw_mode == 2:
        stroke_weight(8)

        for i in range(point_count + 1):
            angle = remap(i, 0, point_count, 0, TWO_PI)

            # amplitude modulation
            x = sin(angle * m.freq_x + radians(m.phi)) * cos(angle * m.mod_freq_x)
            y = sin(angle * m.freq_y) * cos(angle * m.mod_freq_y)

            x = x * (width / 2 - 50)
            y = y * (height / 2 - 50)

            if i > 0:
                w = dist(x, y, 0, 0)
                line_alpha = remap(w, 0, m.max_dist, 255, 0)
                stroke(i % 2 * 2 / 255, line_alpha / 255)
                line(old_x, old_y, x, y)

            old_x = x
            old_y = y


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + ".png")

    if key == "d" or key == "D":
        if m.draw_mode == 1:
            m.draw_mode = 2
        else:
            m.draw_mode = 1

    if key == "1":
        m.freq_x -= 1
    if key == "2":
        m.freq_x += 1
    m.freq_x = max(m.freq_x, 1)

    if key == "3":
        m.freq_y -= 1
    if key == "4":
        m.freq_y += 1
    m.freq_y = max(m.freq_y, 1)

    if key_code == LEFT_ARROW:
        m.phi -= 15
    if key_code == RIGHT_ARROW:
        m.phi += 15

    if key == "7":
        m.mod_freq_x -= 1
    if key == "8":
        m.mod_freq_x += 1
    m.mod_freq_x = max(m.mod_freq_x, 1)

    if key == "9":
        m.mod_freq_y -= 1
    if key == "0":
        m.mod_freq_y += 1
    m.mod_freq_y = max(m.mod_freq_y, 1)

    print("freqX: " + str(m.freq_x) + ", freqY: " + str(m.freq_y) + ", phi: " + str(m.phi) + ", modFreqX: " + str(m.mod_freq_x) + ", modFreqY: " + str(m.mod_freq_y))


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
