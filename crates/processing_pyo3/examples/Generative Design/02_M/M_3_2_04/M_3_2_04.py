# M_3_2_04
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

# draws a mesh using u-v-coordinates. change u and v ranges using different keys
#
# MOUSE
# click + drag        : rotate
#
# KEYS
# 1/2                 : uMin -/+
# 3/4                 : uMax -/+
# 5/6                 : vMin -/+
# 7/8                 : vMax -/+
# arrow left/right    : uMin, uMax -/+
# arrow down/up       : vMin, vMax -/+
from datetime import datetime

from processing_py import *

# grid definition horizontal
u_count = 30

# grid definition vertical
v_count = 30


class Model:
    def __init__(self):
        self.u_min = 0
        self.u_max = 5

        self.v_min = -1
        self.v_max = 1

        # view rotation
        self.click_x = 0
        self.click_y = 0
        self.rotation_x = 1
        self.rotation_y = 0.3
        self.target_rotation_x = 0
        self.target_rotation_y = 0
        self.click_rotation_x = 0
        self.click_rotation_y = 0


def setup():
    size(800, 800)
    mode_3d()
    return Model()


def draw(m):
    background(1.0)
    fill(1.0)
    stroke_weight(1 / 200.0)

    set_view(m)

    scale(200)

    # draw mesh
    for iv in range(v_count - 1, -1, -1):
        begin_shape(QUAD_STRIP)
        for iu in range(u_count + 1):
            u = remap(iu, 0, u_count, m.u_min, m.u_max)
            v = remap(iv, 0, v_count, m.v_min, m.v_max)

            x = 0.75 * v
            y = sin(u) * v
            z = cos(u) * cos(v)
            vertex(x, y, z)

            v = remap(iv + 1, 0, v_count, m.v_min, m.v_max)
            x = 0.75 * v
            y = sin(u) * v
            z = cos(u) * cos(v)
            vertex(x, y, z)
        end_shape()


def key_pressed(m):
    if key == "1":
        m.u_min -= 0.1
    if key == "2":
        m.u_min += 0.1
    if key == "3":
        m.u_max -= 0.1
    if key == "4":
        m.u_max += 0.1
    if key == "5":
        m.v_min -= 0.1
    if key == "6":
        m.v_min += 0.1
    if key == "7":
        m.v_max -= 0.1
    if key == "8":
        m.v_max += 0.1

    if key_code == LEFT_ARROW:
        m.u_min -= 0.1
        m.u_max -= 0.1
    if key_code == RIGHT_ARROW:
        m.u_min += 0.1
        m.u_max += 0.1
    if key_code == DOWN_ARROW:
        m.v_min -= 0.1
        m.v_max -= 0.1
    if key_code == UP_ARROW:
        m.v_min += 0.1
        m.v_max += 0.1

    print("U Range: " + f"{m.u_min:.1f}" + " - " + f"{m.u_max:.1f}" + " | V Range: " + f"{m.v_min:.1f}" + " - " + f"{m.v_max:.1f}")


def mouse_pressed(m):
    m.click_x = mouse_x
    m.click_y = mouse_y
    m.click_rotation_x = m.rotation_x
    m.click_rotation_y = m.rotation_y


def set_view(m):
    # translate(width * 0.5, height * 0.5) is not needed: the 3D origin is the canvas center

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
