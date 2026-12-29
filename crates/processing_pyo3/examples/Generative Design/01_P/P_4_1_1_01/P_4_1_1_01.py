# P_4_1_1_01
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

# cutting and multiplying an area of the image
#
# MOUSE
# position x/y         : area position
# left click           : multiply the area
#
# KEYS
# 1-3                  : area size
# r                    : toggle random area
# s                    : save png
from datetime import datetime

from processing_py import *


class Model:
    def __init__(self):
        self.img = load_image("data/image.jpg")

        self.tile_count_x = 4
        self.tile_count_y = 4
        tile_count = self.tile_count_x * self.tile_count_y
        self.image_tiles = [None] * tile_count

        self.tile_width = width // self.tile_count_y
        self.tile_height = height // self.tile_count_x

        self.crop_x = 0
        self.crop_y = 0

        self.select_mode = True
        self.random_mode = False


def setup():
    size(1600, 1200)
    m = Model()
    image(m.img, 0, 0)
    no_cursor()
    return m


def draw(m):
    if m.select_mode == True:
        # in selection mode, a white selection rectangle is drawn over the image
        m.crop_x = constrain(int(mouse_x), 0, width - m.tile_width)
        m.crop_y = constrain(int(mouse_y), 0, height - m.tile_height)
        image(m.img, 0, 0)
        no_fill()
        stroke(1.0)
        rect(m.crop_x, m.crop_y, m.tile_width, m.tile_height)
    else:
        # reassemble image
        i = 0
        for grid_y in range(m.tile_count_y):
            for grid_x in range(m.tile_count_x):
                image(m.image_tiles[i], grid_x * m.tile_width, grid_y * m.tile_height)
                i += 1


def crop_tiles(m):
    m.tile_width = width // m.tile_count_y
    m.tile_height = height // m.tile_count_x
    tile_count = m.tile_count_x * m.tile_count_y
    m.image_tiles = [None] * tile_count

    i = 0
    for grid_y in range(m.tile_count_y):
        for grid_x in range(m.tile_count_x):
            if m.random_mode:
                m.crop_x = int(random(mouse_x - m.tile_width / 2, mouse_x + m.tile_width / 2))
                m.crop_y = int(random(mouse_y - m.tile_height / 2, mouse_y + m.tile_height / 2))
            m.crop_x = constrain(m.crop_x, 0, width - m.tile_width)
            m.crop_y = constrain(m.crop_y, 0, height - m.tile_height)
            m.image_tiles[i] = m.img.get(m.crop_x, m.crop_y, m.tile_width, m.tile_height)
            i += 1


def mouse_moved(m):
    m.select_mode = True


def mouse_released(m):
    m.select_mode = False
    crop_tiles(m)


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")

    if key == "r" or key == "R":
        m.random_mode = not m.random_mode
        crop_tiles(m)

    if key == "1":
        m.tile_count_y = 4
        m.tile_count_x = 4
        crop_tiles(m)
    if key == "2":
        m.tile_count_y = 10
        m.tile_count_x = 10
        crop_tiles(m)
    if key == "3":
        m.tile_count_y = 20
        m.tile_count_x = 20
        crop_tiles(m)


# timestamp
def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
