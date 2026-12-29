# P_4_3_3_02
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

# generating a drawing with 3 brushes by analysing live video
#
# KEYS
# q                   : stop drawing
# w                   : continue drawing
# s                   : save png
from datetime import datetime

from processing_py import *

max_counter = 100000


class Model:
    def __init__(self):
        self.video = create_webcam(width, height, 30)  # GAP: create_webcam() is missing from the shipped build (the engine's "webcam" feature is off)

        self.x1 = 0
        self.y1 = height // 2
        self.x2 = width // 2
        self.y2 = 0
        self.x3 = width
        self.y3 = height // 2

        self.counter = 0


def setup():
    size(640, 480)
    background(1.0)
    return Model()


def draw(m):
    no_fill()

    # get actual web cam image
    m.video.load_pixels()  # GAP: Webcam.load_pixels() is missing

    # first line
    pixel_index = int((m.video.width - 1 - int(m.x1)) + int(m.y1) * m.video.width)  # GAP: Webcam.width is missing
    c = m.video.pixels[pixel_index]  # GAP: Webcam.pixels is missing
    hue_value = hue(c)
    stroke_weight(hue_value / 50)
    stroke(c)

    begin_shape()
    curve_vertex(m.x1, m.y1)
    curve_vertex(m.x1, m.y1)
    for i in range(7):
        curve_point_x = constrain(m.x1 + random(-50, 50), 0, width - 1)
        curve_point_y = constrain(m.y1 + random(-50, 50), 0, height - 1)
        curve_vertex(curve_point_x, curve_point_y)
    curve_vertex(curve_point_x, curve_point_y)
    end_shape()
    m.x1 = curve_point_x
    m.y1 = curve_point_y

    # second line
    pixel_index = int((m.video.width - 1 - int(m.x2)) + int(m.y2) * m.video.width)
    c = m.video.pixels[pixel_index]
    saturation_value = saturation(c) * 100
    stroke_weight(saturation_value / 2)
    stroke(c)

    begin_shape()
    curve_vertex(m.x2, m.y2)
    curve_vertex(m.x2, m.y2)
    for i in range(7):
        curve_point_x = constrain(m.x2 + random(-50, 50), 0, width - 1)
        curve_point_y = constrain(m.y2 + random(-50, 50), 0, height - 1)
        curve_vertex(curve_point_x, curve_point_y)
    curve_vertex(curve_point_x, curve_point_y)
    end_shape()
    m.x2 = curve_point_x
    m.y2 = curve_point_y

    # third line
    pixel_index = int((m.video.width - 1 - int(m.x3)) + int(m.y3) * m.video.width)
    c = m.video.pixels[pixel_index]
    brightness_value = brightness(c) * 100
    stroke_weight(brightness_value / 100)
    stroke(c)

    begin_shape()
    curve_vertex(m.x3, m.y3)
    curve_vertex(m.x3, m.y3)
    for i in range(7):
        curve_point_x = constrain(m.x3 + random(-50, 50), 0, width - 1)
        curve_point_y = constrain(m.y3 + random(-50, 50), 0, height - 1)
        curve_vertex(curve_point_x, curve_point_y)
    curve_vertex(curve_point_x, curve_point_y)
    end_shape()
    m.x3 = curve_point_x
    m.y3 = curve_point_y

    m.counter += 1
    if m.counter >= max_counter:
        no_loop()


def key_pressed():
    if key_code == BACKSPACE:
        background(1.0)


def key_released():
    if key == "s":
        save_frame(timestamp() + "_##.png")
    if key == "q":
        no_loop()
    if key == "w":
        loop()


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
