# M_2_4_01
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

# draws a three dimensional lissajous curve
#
# MOUSE
# right click + drag  : camera controls
#
# KEYS
# 1/2                 : frequency x -/+
# 3/4                 : frequency y -/+
# 5/6                 : frequency z -/+
# arrow left/right    : phi x -/+
# arrow down/up       : phi y -/+
# s                   : save png
#
# The high resolution export (TileSaver, key p) of the original is not ported.
from processing_py import *

point_count = 600

# ------ mouse interaction ------
zoom = -400


class Model:
    def __init__(self):
        self.freq_x = 1
        self.freq_y = 4
        self.freq_z = 2
        self.phi_x = 0
        self.phi_y = 0

        # the triangles and the path are kept as geometries, rebuilt whenever the points change
        self.triangles = None
        self.path = None

        # ------ mouse interaction ------
        self.click_x = 0
        self.click_y = 0
        self.rotation_x = 0
        self.rotation_y = 0
        self.target_rotation_x = 0
        self.target_rotation_y = 0
        self.click_rotation_x = 0
        self.click_rotation_y = 0


def setup():
    size(600, 600)
    mode_3d()
    roughness(0.6)

    m = Model()
    calculate_lissajous_points(m)
    return m


def draw(m):
    background(1.0)

    lights()

    # ------ set view ------
    translate(0, 0, zoom)

    if mouse_is_pressed and mouse_button == RIGHT:
        offset_x = mouse_x - m.click_x
        offset_y = mouse_y - m.click_y

        m.target_rotation_x = min(max(m.click_rotation_x + offset_y / width * TWO_PI, -HALF_PI), HALF_PI)
        m.target_rotation_y = m.click_rotation_y + offset_x / height * TWO_PI

    m.rotation_x += (m.target_rotation_x - m.rotation_x) * 0.25
    m.rotation_y += (m.target_rotation_y - m.rotation_y) * 0.25
    rotate_x(-m.rotation_x)
    rotate_y(m.rotation_y)

    # ------ draw triangles ------
    no_stroke()
    fill(1.0)
    draw_geometry(m.triangles)

    # ------ draw lissajous path ------
    stroke(0.0)
    stroke_weight(1)
    no_fill()
    draw_geometry(m.path)


def calculate_lissajous_points(m):
    lissajous_points = []
    f = width / 2

    for i in range(point_count + 1):
        angle = remap(i, 0, point_count, 0, TWO_PI)
        x = sin(angle * m.freq_x + radians(m.phi_x)) * sin(angle * 2) * f
        y = sin(angle * m.freq_y + radians(m.phi_y)) * f
        z = sin(angle * m.freq_z) * f
        lissajous_points.append(Vec3(x, y, z))

    # ------ triangles ------
    m.triangles = create_geometry(topology=TRIANGLES)
    for i in range(point_count - 2):
        if i % 3 == 0:
            # lit geometry needs a normal per vertex
            n = lissajous_points[i].cross(lissajous_points[i + 2])
            n = n.normalized()
            m.triangles.normal(n.x, n.y, n.z)
            # gradient for every trinangle to lissajou path
            m.triangles.color(50 / 255, 50 / 255, 50 / 255, 1.0)
            m.triangles.vertex(0, 0, 0)
            m.triangles.color(200 / 255, 200 / 255, 200 / 255, 1.0)
            m.triangles.vertex(lissajous_points[i].x, lissajous_points[i].y, lissajous_points[i].z)
            m.triangles.vertex(lissajous_points[i + 2].x, lissajous_points[i + 2].y, lissajous_points[i + 2].z)

    # ------ lissajous path ------
    m.path = create_geometry(topology=LINE_STRIP)
    for i in range(point_count + 1):
        m.path.color(1.0, 1.0, 1.0, 1.0)
        m.path.vertex(lissajous_points[i].x, lissajous_points[i].y, lissajous_points[i].z)


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(str(m.freq_x) + "_" + str(m.freq_y) + "_" + str(m.freq_z) + "_" + str(int(m.phi_x)) + "_" + str(int(m.phi_y)) + ".png")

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

    if key == "5":
        m.freq_z -= 1
    if key == "6":
        m.freq_z += 1
    m.freq_z = max(m.freq_z, 1)

    if key_code == LEFT_ARROW:
        m.phi_x -= 15
    if key_code == RIGHT_ARROW:
        m.phi_x += 15

    if key_code == DOWN_ARROW:
        m.phi_y -= 15
    if key_code == UP_ARROW:
        m.phi_y += 15

    calculate_lissajous_points(m)

    print("freqX: " + str(m.freq_x) + ", freqY: " + str(m.freq_y) + ", freqZ: " + str(m.freq_z) + ", phiX: " + str(m.phi_x) + ", phiY: " + str(m.phi_y))


def mouse_pressed(m):
    m.click_x = mouse_x
    m.click_y = mouse_y
    m.click_rotation_x = m.rotation_x
    m.click_rotation_y = m.rotation_y


run()
