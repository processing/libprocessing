# M_2_3_01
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

# draws an amplitude modulated oscillator
#
# KEYS
# i                 : toggle draw info signal
# c                 : toggle draw carrier signal
# 1/2               : info signal frequency -/+
# arrow left/right  : info signal phi -/+
# 7/8               : carrier signal frequency -/+ (modulation frequency)
# s                 : save png
from datetime import datetime

from processing_py import *

draw_combination = True


class Model:
    def __init__(self):
        self.point_count = width
        self.freq = 2
        self.phi = 0
        self.mod_freq = 12

        self.draw_frequency = True
        self.draw_modulation = True


def setup():
    size(800, 400)
    return Model()


def draw(m):
    background(1.0)
    stroke_weight(1)
    no_fill()

    translate(0, height / 2)

    # draw oscillator with freq and phi
    if m.draw_frequency:
        stroke(0.0, 0.51, 0.64)
        begin_shape()
        for i in range(m.point_count + 1):
            angle = remap(i, 0, m.point_count, 0, TWO_PI)
            y = sin(angle * m.freq + radians(m.phi))
            y = y * (height // 4)
            vertex(i, y)
        end_shape()

    # draw oscillator with modFreq
    if m.draw_modulation:
        stroke(0.0, 0.51, 0.64, 0.5)
        begin_shape()
        for i in range(m.point_count + 1):
            angle = remap(i, 0, m.point_count, 0, TWO_PI)
            y = cos(angle * m.mod_freq)
            y = y * (height // 4)
            vertex(i, y)
        end_shape()

    # draw both combined
    stroke(0.0)
    stroke_weight(2)
    begin_shape()
    for i in range(m.point_count + 1):
        angle = remap(i, 0, m.point_count, 0, TWO_PI)
        info = sin(angle * m.freq + radians(m.phi))
        carrier = cos(angle * m.mod_freq)
        y = info * carrier
        y = y * (height // 4)
        vertex(i, y)
    end_shape()


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + ".png")

    if key == "i" or key == "I":
        m.draw_frequency = not m.draw_frequency
    if key == "c" or key == "C":
        m.draw_modulation = not m.draw_modulation

    if key == "1":
        m.freq -= 1
    if key == "2":
        m.freq += 1
    m.freq = max(m.freq, 1)

    if key_code == LEFT_ARROW:
        m.phi -= 15
    if key_code == RIGHT_ARROW:
        m.phi += 15

    if key == "7":
        m.mod_freq -= 1
    if key == "8":
        m.mod_freq += 1
    m.mod_freq = max(m.mod_freq, 1)

    print("freq: " + str(m.freq) + ", phi: " + str(m.phi) + ", modFreq: " + str(m.mod_freq))


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
