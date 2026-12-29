# P_2_3_7_01
#
# Generative Gestaltung – Creative Coding im Web
# ISBN: 978-3-87439-902-9, First Edition, Hermann Schmidt, Mainz, 2018
# Benedikt Groß, Hartmut Bohnacker, Julia Laub, Claudius Lazzeroni
# with contributions by Joey Lee and Niels Poldervaart
# Copyright 2018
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
# Ported from the p5.js original to processing_py.

# Simple drawing tool where mouse input gets mirrored over multiple axes
#
# MOUSE
# left click          : draw line
#
# KEYS
# 1                   : toggle vertical mirror
# 2                   : toggle horizontal mirror
# 3                   : toggle diagonal mirror 1
# 4                   : toggle diagonal mirror 2
# 5-9                 : change color
# 0                   : color white (eraser)
# arrow up            : increase line weight
# arrow down          : decrease line weight
# arrow right         : increase number of tiles
# arrow left          : decrease number of tiles
# d                   : show/hide mirror axes
# del, backspace      : clear screen
# s                   : save png
#
# CONTRIBUTED BY
# [Niels Poldervaart](http://NielsPoldervaart.nl)
from datetime import datetime

from processing_py import *


class Model:
    def __init__(self):
        self.line_width = 3
        self.line_color = color(0.0)

        self.mv = True
        self.mh = True
        self.md1 = True
        self.md2 = True
        self.pen_count = 1

        self.show_axes = True

        # Create an offscreen graphics object to draw into
        self.img = create_graphics(width, height)
        self.img.pixel_density(1)


def setup():
    # Please work with a square canvas
    size(800, 800)
    no_cursor()
    no_fill()

    background(1.0)
    return Model()


def draw(m):
    background(1.0)
    image(m.img, 0, 0)

    m.img.begin_draw()
    m.img.stroke_weight(m.line_width)
    m.img.stroke(m.line_color)

    if mouse_is_pressed and mouse_button == LEFT:
        w = width / m.pen_count
        h = height / m.pen_count
        x = mouse_x % w
        y = mouse_y % h
        px = x - (mouse_x - pmouse_x)
        py = y - (mouse_y - pmouse_y)

        for i in range(m.pen_count):
            for j in range(m.pen_count):
                ox = i * w
                oy = j * h

                # Normal position
                m.img.line(x + ox, y + oy, px + ox, py + oy)
                # Horizontal mirror or all three other mirrors
                if m.mh or m.md2 and m.md1 and m.mv:
                    m.img.line(w - x + ox, y + oy, w - px + ox, py + oy)
                # Vertical mirror
                if m.mv or m.md2 and m.md1 and m.mh:
                    m.img.line(x + ox, h - y + oy, px + ox, h - py + oy)
                # Horizontal and vertical mirror
                if m.mv and m.mh or m.md2 and m.md1:
                    m.img.line(w - x + ox, h - y + oy, w - px + ox, h - py + oy)

                # When mirroring diagonally, flip X and Y inputs.
                if m.md1 or m.md2 and m.mv and m.mh:
                    m.img.line(y + ox, x + oy, py + ox, px + oy)
                if m.md1 and m.mh or m.md2 and m.mv:
                    m.img.line(y + ox, w - x + oy, py + ox, w - px + oy)
                if m.md1 and m.mv or m.md2 and m.mh:
                    m.img.line(h - y + ox, x + oy, h - py + ox, px + oy)
                if m.md1 and m.mv and m.mh or m.md2:
                    m.img.line(h - y + ox, w - x + oy, h - py + ox, w - px + oy)
    m.img.end_draw()

    if m.show_axes:
        w = width / m.pen_count
        h = height / m.pen_count

        # draw mirror axes and tiles
        for i in range(m.pen_count):
            for j in range(m.pen_count):
                x = i * w
                y = j * h

                stroke(0.0, 50 / 255)
                stroke_weight(1)
                if m.mh:
                    line(x + w / 2, y, x + w / 2, y + h)
                if m.mv:
                    line(x, y + h / 2, x + w, y + h / 2)
                if m.md1:
                    line(x, y, x + w, y + h)
                if m.md2:
                    line(x + w, y, x, y + h)

                stroke(15 / 255, 233 / 255, 118 / 255, 50 / 255)
                stroke_weight(1)
                rect(i * w, j * h, w - 1, h - 1)

        # draw pen
        fill(m.line_color)
        no_stroke()
        ellipse(mouse_x, mouse_y, m.line_width + 2, m.line_width + 2)
        stroke(0.0, 50 / 255)
        no_fill()
        ellipse(mouse_x, mouse_y, m.line_width + 1, m.line_width + 1)


def key_pressed(m):
    if key == "s" or key == "S":
        save_frame(timestamp() + "_##.png")
    if key_code == DELETE or key_code == BACKSPACE:
        m.img.begin_draw()
        m.img.clear()
        m.img.end_draw()

    if key_code == RIGHT_ARROW:
        m.pen_count += 1
    if key_code == LEFT_ARROW:
        m.pen_count = max(1, m.pen_count - 1)

    if key_code == UP_ARROW:
        m.line_width += 1
    if key_code == DOWN_ARROW:
        m.line_width = max(1, m.line_width - 1)

    if key == "1":
        m.mv = not m.mv
    if key == "2":
        m.mh = not m.mh
    if key == "3":
        m.md1 = not m.md1
    if key == "4":
        m.md2 = not m.md2

    if key == "5":
        m.line_color = color(0.0)
    if key == "6":
        m.line_color = color(15 / 255, 233 / 255, 118 / 255)
    if key == "7":
        m.line_color = color(245 / 255, 95 / 255, 80 / 255)
    if key == "8":
        m.line_color = color(65 / 255, 105 / 255, 185 / 255)
    if key == "9":
        m.line_color = color(1.0, 231 / 255, 108 / 255)
    if key == "0":
        m.line_color = color(1.0)

    if key == "d" or key == "D":
        m.show_axes = not m.show_axes


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
