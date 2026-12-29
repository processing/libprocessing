# P_2_3_6_02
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

# draw tool. draws a specific module according to
# its east, south, west and north neighbours.
# with switchable tileset
#
# MOUSE
# drag left           : draw new module
# drag right          : delete a module
#
# KEYS
# 1-8                 : switch tileset
# y,x,c,v,b           : switch colors
# del, backspace      : clear screen
# r                   : random tiles
# s                   : save png
# g                   : toogle. show grid
# d                   : toogle. show module values
from datetime import datetime

from processing_py import *

tile_size = 30

modules = ["A", "B", "C", "D", "E", "F", "G", "H"]


class Model:
    def __init__(self):
        self.grid_resolution_x = round(width / tile_size) + 2
        self.grid_resolution_y = round(height / tile_size) + 2
        self.draw_grid_on = True
        self.tiles = []
        self.tile_colors = []
        self.active_tile_color = color(0.0)

        self.random_mode = False

        self.modules_a = []
        self.modules_b = []
        self.modules_c = []
        self.modules_d = []
        self.modules_e = []
        self.modules_f = []
        self.modules_g = []
        self.modules_h = []

        self.active_moduls_set = "A"

        self.font = create_font("sans-serif")
        self.debug_mode = False


def setup():
    # use full screen size
    size(display_width, display_height)
    # size(600, 600)
    cursor(CROSS)
    m = Model()
    text_font(m.font)
    text_size(8)
    text_align(CENTER, CENTER)

    for grid_x in range(m.grid_resolution_x):
        m.tiles.append(["0"] * m.grid_resolution_y)
        m.tile_colors.append([None] * m.grid_resolution_y)
    init_tiles(m)

    # load svg modules
    for i in range(16):
        m.modules_a.append(load_svg("data/A_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_b.append(load_svg("data/B_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_c.append(load_svg("data/C_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_d.append(load_svg("data/D_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_e.append(load_svg("data/E_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_f.append(load_svg("data/F_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_g.append(load_svg("data/J_" + str(i).zfill(2) + ".svg").geometry())
        m.modules_h.append(load_svg("data/K_" + str(i).zfill(2) + ".svg").geometry())

        # disable Style
        m.modules_a[i].clear_colors()
        m.modules_b[i].clear_colors()
        m.modules_c[i].clear_colors()
        m.modules_d[i].clear_colors()
        m.modules_e[i].clear_colors()
        m.modules_f[i].clear_colors()
        m.modules_g[i].clear_colors()
        m.modules_h[i].clear_colors()

    return m


def draw(m):
    text_font(m.font)
    text_size(8)
    text_align(CENTER, CENTER)
    background(1.0)

    if mouse_is_pressed and mouse_button == LEFT:
        set_tile(m)
    if mouse_is_pressed and mouse_button == RIGHT:
        unset_tile(m)

    if m.draw_grid_on:
        draw_grid(m)
    draw_moduls(m)


def init_tiles(m):
    for grid_y in range(m.grid_resolution_y):
        for grid_x in range(m.grid_resolution_x):
            m.tiles[grid_x][grid_y] = "0"
            m.tile_colors[grid_x][grid_y] = hsva(random(255), 0.0, constrain(random(255) / 100, 0, 1))


def set_tile(m):
    # convert mouse position to grid coordinates
    grid_x = floor(mouse_x / tile_size) + 1
    grid_x = constrain(grid_x, 1, m.grid_resolution_x - 2)
    grid_y = floor(mouse_y / tile_size) + 1
    grid_y = constrain(grid_y, 1, m.grid_resolution_y - 2)
    m.tiles[grid_x][grid_y] = m.active_moduls_set
    m.tile_colors[grid_x][grid_y] = m.active_tile_color


def unset_tile(m):
    grid_x = floor(mouse_x / tile_size) + 1
    grid_x = constrain(grid_x, 1, m.grid_resolution_x - 2)
    grid_y = floor(mouse_y / tile_size) + 1
    grid_y = constrain(grid_y, 1, m.grid_resolution_y - 2)
    m.tiles[grid_x][grid_y] = "0"


def draw_grid(m):
    rect_mode(CENTER)
    for grid_y in range(m.grid_resolution_y):
        for grid_x in range(m.grid_resolution_x):
            pos_x = tile_size * grid_x - tile_size / 2
            pos_y = tile_size * grid_y - tile_size / 2
            stroke_weight(0.15)
            fill(1.0)
            if m.debug_mode:
                if m.tiles[grid_x][grid_y] == "1":
                    fill(1.0)
            stroke(0.0)
            no_fill()
            rect(pos_x, pos_y, tile_size, tile_size)


def draw_moduls(m):
    if m.random_mode:
        m.active_moduls_set = modules[int(random(len(modules)))]

    for grid_y in range(1, m.grid_resolution_y - 1):
        for grid_x in range(1, m.grid_resolution_x - 1):
            # use only active tiles
            current_tile = m.tiles[grid_x][grid_y]
            if current_tile != "0":
                binary_result = ""
                # check the four neighbours. is it active (not '0')?
                # create a binary result out of it, eg. 1011
                # binary_result = north + west + south + east
                # north
                if m.tiles[grid_x][grid_y - 1] != "0":
                    binary_result = "1"
                else:
                    binary_result = "0"
                # west
                if m.tiles[grid_x - 1][grid_y] != "0":
                    binary_result += "1"
                else:
                    binary_result += "0"
                # south
                if m.tiles[grid_x][grid_y + 1] != "0":
                    binary_result += "1"
                else:
                    binary_result += "0"
                # east
                if m.tiles[grid_x + 1][grid_y] != "0":
                    binary_result += "1"
                else:
                    binary_result += "0"

                # convert the binary string to a decimal value from 0-15
                decimal_result = int(binary_result, 2)
                pos_x = tile_size * grid_x - tile_size / 2
                pos_y = tile_size * grid_y - tile_size / 2

                fill(m.tile_colors[grid_x][grid_y])
                no_stroke()

                # decimal_result is the also the index for the shape array
                if current_tile == "A":
                    draw_geometry(m.modules_a[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "B":
                    draw_geometry(m.modules_b[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "C":
                    draw_geometry(m.modules_c[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "D":
                    draw_geometry(m.modules_d[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "E":
                    draw_geometry(m.modules_e[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "F":
                    draw_geometry(m.modules_f[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "G":
                    draw_geometry(m.modules_g[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)
                elif current_tile == "H":
                    draw_geometry(m.modules_h[decimal_result], pos_x - tile_size / 2, pos_y - tile_size / 2, tile_size, tile_size)

                if m.debug_mode:
                    fill(1.0)
                    text(current_tile + "\n" + str(decimal_result) + "\n" + binary_result, pos_x, pos_y)


def key_released(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key_code == DELETE or key_code == BACKSPACE:
        init_tiles(m)
    if key == "g" or key == "G":
        m.draw_grid_on = not m.draw_grid_on
    if key == "d" or key == "D":
        m.debug_mode = not m.debug_mode
    if key == "r" or key == "R":
        m.random_mode = not m.random_mode
    if key == "1":
        m.active_moduls_set = "A"
    if key == "2":
        m.active_moduls_set = "B"
    if key == "3":
        m.active_moduls_set = "C"
    if key == "4":
        m.active_moduls_set = "D"
    if key == "5":
        m.active_moduls_set = "E"
    if key == "6":
        m.active_moduls_set = "F"
    if key == "7":
        m.active_moduls_set = "G"
    if key == "8":
        m.active_moduls_set = "H"

    if key == "y" or key == "Y":
        m.active_tile_color = color(0.0)
    if key == "x" or key == "X":
        m.active_tile_color = hsva(52, 1.0, 0.71)
    if key == "c" or key == "C":
        m.active_tile_color = hsva(192, 1.0, 0.64)
    if key == "v" or key == "V":
        m.active_tile_color = hsva(273, 0.73, 0.51)
    if key == "b" or key == "B":
        m.active_tile_color = hsva(323, 1.0, 0.77)


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
