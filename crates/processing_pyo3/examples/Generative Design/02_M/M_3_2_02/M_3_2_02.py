# M_3_2_02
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

# draws a grid with a radial wave
#
# MOUSE
# click + drag        : rotate
from datetime import datetime

from processing_py import *

# number of grid points horizontal
x_count = 30
# number of grid points vertical
y_count = 30


class Model:
    def __init__(self):
        # view rotation
        self.click_x = 0
        self.click_y = 0
        self.rotation_x = -0.3
        self.rotation_y = 0.7
        self.target_rotation_x = -0.3
        self.target_rotation_y = 0.7
        self.click_rotation_x = 0
        self.click_rotation_y = 0


def setup():
    size(800, 800)
    mode_3d()
    return Model()


def draw(m):
    background(1.0)
    fill(1.0)
    stroke_weight(1 / 20.0)

    set_view(m)

    scale(20)

    # draw mesh
    # for y in range(y_count - 1, -1, -1):  # reversed order, better for pdf output
    for y in range(y_count + 1):
        begin_shape(QUAD_STRIP)
        for x in range(x_count + 1):
            z = sin(sqrt(x * x + y * y))
            vertex(x, y, z)

            z = sin(sqrt(x * x + (y + 1) * (y + 1)))
            vertex(x, y + 1, z)
        end_shape()


def mouse_pressed(m):
    m.click_x = mouse_x
    m.click_y = mouse_y
    m.click_rotation_x = m.rotation_x
    m.click_rotation_y = m.rotation_y


def set_view(m):
    # the 3D origin is the canvas center
    translate(width * 0.1 - width * 0.5, height * 0.2 - height * 0.5)

    if mouse_is_pressed:
        offset_x = mouse_x - m.click_x
        offset_y = mouse_y - m.click_y
        m.target_rotation_x = m.click_rotation_x + offset_x / width * TWO_PI
        m.target_rotation_y = min(max(m.click_rotation_y + offset_y / height * TWO_PI, -HALF_PI), HALF_PI)
        m.rotation_x += (m.target_rotation_x - m.rotation_x) * 0.25
        m.rotation_y += (m.target_rotation_y - m.rotation_y) * 0.25
    rotate_x(-m.rotation_y)
    rotate_y(m.rotation_x)


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
