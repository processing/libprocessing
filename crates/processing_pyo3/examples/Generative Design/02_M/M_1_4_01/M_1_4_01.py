# M_1_4_01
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

# creates a terrain like mesh based on noise values.
#
# MOUSE
# position x/y + left drag   : specify noise input range
# position x/y + right drag  : camera controls
#
# KEYS
# l                          : toogle display strokes on/off
# arrow up                   : noise falloff +
# arrow down                 : noise falloff -
# arrow left                 : noise octaves -
# arrow right                : noise octaves +
# space                      : new noise seed
# +                          : zoom in
# -                          : zoom out
# s                          : save png
from datetime import datetime

from processing_py import *

# ------ mesh ------
tile_count = 50
z_scale = 150

# ------ mesh coloring ------
threshold = 0.30


class Model:
    def __init__(self):
        # ------ noise ------
        self.noise_x_range = 10
        self.noise_y_range = 10
        self.octaves = 4
        self.falloff = 0.5

        # ------ mesh coloring ------
        self.mid_color = hsva(191, 0.99, 0.63)
        self.top_color = hsva(0, 0.0, 1.0)
        self.bottom_color = hsva(0, 0.0, 0.0)
        self.stroke_color = hsva(0, 0.0, 0.0)

        # ------ mouse interaction ------
        self.click_x = 0
        self.click_y = 0
        self.zoom = -280
        self.rotation_x = 0
        self.rotation_z = 0
        self.target_rotation_x = -PI / 3
        self.target_rotation_z = 0
        self.click_rotation_x = 0
        self.click_rotation_z = 0

        # ------ image output ------
        self.show_stroke = True


def setup():
    size(800, 800)
    mode_3d()
    roughness(0.6)
    cursor(CROSS)
    return Model()


def draw(m):
    if m.show_stroke:
        stroke(m.stroke_color)
    else:
        no_stroke()

    background(1.0)
    lights()

    # ------ set view ------
    push_matrix()
    translate(0, 0, m.zoom)

    if mouse_is_pressed and mouse_button == RIGHT:
        offset_x = mouse_x - m.click_x
        offset_y = mouse_y - m.click_y
        m.target_rotation_x = min(max(m.click_rotation_x + offset_y / width * TWO_PI, -HALF_PI), HALF_PI)
        m.target_rotation_z = m.click_rotation_z + offset_x / height * TWO_PI
    m.rotation_x += (m.target_rotation_x - m.rotation_x) * 0.25
    m.rotation_z += (m.target_rotation_z - m.rotation_z) * 0.25
    rotate_x(-m.rotation_x)
    rotate_z(-m.rotation_z)

    # ------ mesh noise ------
    if mouse_is_pressed and mouse_button == LEFT:
        m.noise_x_range = int(mouse_x / 10)
        m.noise_y_range = int(mouse_y / 10)

    noise_detail(m.octaves, m.falloff)
    noise_y_max = 0

    tile_size_y = height / tile_count
    noise_step_y = m.noise_y_range / tile_count

    for mesh_y in range(tile_count + 1):
        # each row is one triangle strip, rebuilt every frame
        strip = create_geometry(topology=TRIANGLE_STRIP)
        for mesh_x in range(tile_count + 1):

            x = remap(mesh_x, 0, tile_count, -width / 2, width / 2)
            y = remap(mesh_y, 0, tile_count, -height / 2, height / 2)

            noise_x = remap(mesh_x, 0, tile_count, 0, m.noise_x_range)
            noise_y = remap(mesh_y, 0, tile_count, 0, m.noise_y_range)
            z1 = noise(noise_x, noise_y)
            z2 = noise(noise_x, noise_y + noise_step_y)

            noise_y_max = max(noise_y_max, z1)
            if z1 <= threshold:
                amount = remap(z1, 0, threshold, 0.15, 1)
                inter_color = lerp_color(m.bottom_color, m.mid_color, amount)
            else:
                amount = remap(z1, threshold, noise_y_max, 0, 1)
                inter_color = lerp_color(m.mid_color, m.top_color, amount)
            strip.color(inter_color)

            strip.vertex(x, y, z1 * z_scale)
            strip.vertex(x, y + tile_size_y, z2 * z_scale)
        draw_geometry(strip)
    pop_matrix()


def mouse_pressed(m):
    m.click_x = mouse_x
    m.click_y = mouse_y
    m.click_rotation_x = m.rotation_x
    m.click_rotation_z = m.rotation_z


def key_pressed(m):
    if key_code == UP_ARROW:
        m.falloff += 0.05
    if key_code == DOWN_ARROW:
        m.falloff -= 0.05
    if m.falloff > 1.0:
        m.falloff = 1.0
    if m.falloff < 0.0:
        m.falloff = 0.0

    if key_code == LEFT_ARROW:
        m.octaves -= 1
    if key_code == RIGHT_ARROW:
        m.octaves += 1
    if m.octaves < 0:
        m.octaves = 0

    if key == "+":
        m.zoom += 20
    if key == "-":
        m.zoom -= 20


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key == "l" or key == "L":
        m.show_stroke = not m.show_stroke
    if key == " ":
        noise_seed(int(random(100000)))


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
