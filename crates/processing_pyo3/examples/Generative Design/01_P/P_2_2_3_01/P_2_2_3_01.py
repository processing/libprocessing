# P_2_2_3_01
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

# form mophing process by connected random agents
#
# MOUSE
# click               : start a new circe
# position x/y        : direction of floating
#
# KEYS
# 1-2                 : fill styles
# f                   : freeze. loop on/off
# Delete/Backspace    : clear display
# s                   : save png
from datetime import datetime

from processing_py import *

form_resolution = 15
step_size = 2
distortion_factor = 1
init_radius = 150


class Model:
    def __init__(self):
        # init form
        self.center_x = width / 2
        self.center_y = height / 2
        self.x = [0.0] * form_resolution
        self.y = [0.0] * form_resolution
        angle = radians(360 / float(form_resolution))
        for i in range(form_resolution):
            self.x[i] = cos(angle * i) * init_radius
            self.y[i] = sin(angle * i) * init_radius

        self.filled = False
        self.freeze = False


def setup():
    size(display_width, display_height)

    stroke(0.0, 0.2)
    background(1.0)
    return Model()


def draw(m):
    x = m.x
    y = m.y
    # floating towards mouse position
    if mouse_x != 0 or mouse_y != 0:
        m.center_x += (mouse_x - m.center_x) * 0.01
        m.center_y += (mouse_y - m.center_y) * 0.01

    # calculate new points
    for i in range(form_resolution):
        x[i] += random(-step_size, step_size)
        y[i] += random(-step_size, step_size)
        # ellipse(x[i], y[i], 5, 5)

    stroke_weight(0.75)
    if m.filled:
        fill(random(1.0))
    else:
        no_fill()

    begin_shape()
    # start controlpoint
    curve_vertex(x[form_resolution - 1] + m.center_x, y[form_resolution - 1] + m.center_y)

    # only these points are drawn
    for i in range(form_resolution):
        curve_vertex(x[i] + m.center_x, y[i] + m.center_y)
    curve_vertex(x[0] + m.center_x, y[0] + m.center_y)

    # end controlpoint
    curve_vertex(x[1] + m.center_x, y[1] + m.center_y)
    end_shape()


# events
def mouse_pressed(m):
    # init form on mouse position
    m.center_x = mouse_x
    m.center_y = mouse_y
    angle = radians(360 / float(form_resolution))
    radius = init_radius * random(0.5, 1.0)
    for i in range(form_resolution):
        m.x[i] = cos(angle * i) * radius
        m.y[i] = sin(angle * i) * radius


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key_code == DELETE or key_code == BACKSPACE:
        background(1.0)

    if key == "1":
        m.filled = False
    if key == "2":
        m.filled = True

    # switch draw loop on/off
    if key == "f" or key == "F":
        m.freeze = not m.freeze
    if m.freeze == True:
        no_loop()
    else:
        loop()


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
