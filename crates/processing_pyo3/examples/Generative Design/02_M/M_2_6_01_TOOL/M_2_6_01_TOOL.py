# M_2_6_01_TOOL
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

# drawing tool that uses the special drawing method of connecting
# all points with every other.
#
# MOUSE
# left click          : set points
# shift + left click  : remove points
# right click + drag  : drag canvas
#
# KEYS
# backspace           : delete last point
# s                   : save png
# i                   : import points from a text file
# e                   : export points to a text file
#
# The controlP5 panel of the original is not ported; its parameters are the
# variables below, change their values to explore the tool. The panel's buttons
# called select_file() (load a background image) and reset().
from datetime import datetime

from processing_py import *

# ------ initial parameters and declarations ------

# minimum distance to previously set point
min_distance = 10  # slider 0 to 30


class Model:
    def __init__(self):
        self.background_image = None
        self.image_alpha = 30  # slider 0 to 100

        self.eraser_radius = 20  # slider 1 to 50

        self.zoom = 1  # slider 0.2 to 5

        self.drawing = False
        self.shift_down = False

        self.point_count = 0
        self.point_list = []

        self.invert_background = False  # toggle
        self.line_weight = 1  # slider 1 to 50
        self.line_alpha = 50  # slider 0 to 100

        self.connect_all_points = True  # toggle
        self.connection_radius = 150  # slider 1 to 500
        self.i1 = 0

        self.min_hue_value = 0  # range slider 0 to 720 (low value)
        self.max_hue_value = 100  # range slider 0 to 720 (high value)
        self.saturation_value = 0  # slider 0 to 100
        self.brightness_value = 0  # slider 0 to 100
        self.invert_hue = False  # toggle

        # ------ mouse interaction ------

        self.dragging = False
        self.offset_x = 0
        self.offset_y = 0
        self.click_x = 0
        self.click_y = 0
        self.click_offset_x = 0
        self.click_offset_y = 0

        # ------ image output ------

        self.save_one_frame = False


def setup():
    size(800, 800)

    background(1.0)

    return Model()


def draw(m):
    # alpha values are in the range 0 to 100
    push_matrix()
    translate(width / 2, height / 2)
    scale(m.zoom)
    translate(-width / 2 + m.offset_x, -height / 2 + m.offset_y)

    bg_color = color(1.0)
    eraser_color = color(0.0)
    if m.invert_background:
        bg_color = color(0.0)
        eraser_color = color(1.0)

    if m.save_one_frame or m.i1 == 0:
        m.i1 = 0

    # canvas dragging
    if m.dragging:
        m.offset_x = m.click_offset_x + (mouse_x - m.click_x) / m.zoom
        m.offset_y = m.click_offset_y + (mouse_y - m.click_y) / m.zoom
        m.i1 = 0

    # set or delete points
    if m.drawing:
        if key_is_pressed and key_code == SHIFT:
            # shift pressed -> delete points
            for i in range(len(m.point_list) - 1, -1, -1):
                p = m.point_list[i]
                x = (mouse_x - width / 2) / m.zoom - m.offset_x + width / 2
                y = (mouse_y - height / 2) / m.zoom - m.offset_y + height / 2
                if dist(p.x, p.y, x, y) <= (m.eraser_radius / m.zoom):
                    del m.point_list[i]
            m.point_count = len(m.point_list)
            m.i1 = 0
        else:
            # set points
            x = (mouse_x - width / 2) / m.zoom - m.offset_x + width / 2
            y = (mouse_y - height / 2) / m.zoom - m.offset_y + height / 2
            if m.point_count > 0:
                p = m.point_list[m.point_count - 1]
                if dist(x, y, p.x, p.y) > min_distance:
                    m.point_list.append(Vec3(x, y, 0))
            else:
                m.point_list.append(Vec3(x, y, 0))
            m.point_count = len(m.point_list)

    # ------ draw everything ------

    stroke_weight(m.line_weight)
    stroke(0.0, m.line_alpha / 100)
    stroke_cap(ROUND)
    no_fill()
    tint(1.0, m.image_alpha / 100)

    if not m.connect_all_points or m.shift_down or m.dragging:
        background(bg_color)
        if m.background_image is not None and not m.save_one_frame:
            image(m.background_image, 0, 0)

        # simple drawing method
        for i in range(1, m.point_count):
            p1 = m.point_list[i - 1]
            p2 = m.point_list[i]
            draw_line(m, p1, p2)
            m.i1 += 1
    else:
        # drawing method where all points are connected with each other
        # alpha depends on distance of the points

        # clear background if drawing of the lines will start from the beginning
        if m.i1 == 0:
            background(bg_color)
            if m.background_image is not None and not m.save_one_frame:
                image(m.background_image, 0, 0)

        # draw lines not all at once, just the next 100 milliseconds to keep performance
        draw_end_time = millis() + 100
        if m.save_one_frame:
            draw_end_time = 2147483647

        while m.i1 < m.point_count and millis() < draw_end_time:
            for i2 in range(m.i1):
                p1 = m.point_list[m.i1]
                p2 = m.point_list[i2]
                draw_line(m, p1, p2)
            m.i1 += 1

    if m.shift_down or m.dragging:
        stroke(0.0)
        for i in range(m.point_count):
            p = m.point_list[i]
            point(p.x, p.y)

    pop_matrix()

    # draw eraser
    if key_is_pressed and key_code == SHIFT:
        stroke_weight(1)
        stroke(eraser_color)
        no_fill()
        ellipse(mouse_x, mouse_y, m.eraser_radius * 2, m.eraser_radius * 2)

    # ------ image output ------

    if m.save_one_frame:
        save_frame(timestamp() + ".png")
        m.save_one_frame = False


def draw_line(m, p1, p2):
    d = dist(p1.x, p1.y, p2.x, p2.y)
    a = pow(1 / (d / m.connection_radius + 1), 6)

    if d <= m.connection_radius:
        if not m.invert_hue:
            h = remap(a, 0, 1, m.min_hue_value, m.max_hue_value) % 360
        else:
            h = remap(1 - a, 0, 1, m.min_hue_value, m.max_hue_value) % 360
        stroke(hsva(h, m.saturation_value / 100, m.brightness_value / 100, (a * m.line_alpha + (m.i1 % 2 * 2)) / 100))
        line(p1.x, p1.y, p2.x, p2.y)


def reset(m):
    m.point_list.clear()
    m.point_count = 0
    m.i1 = 0
    m.offset_x = 0
    m.offset_y = 0

    # reset parameters
    m.image_alpha = 30.0
    m.eraser_radius = 20.0
    m.zoom = 1.0
    m.invert_background = False
    m.line_weight = 1.0
    m.line_alpha = 50.0
    m.min_hue_value = 0
    m.max_hue_value = 100
    m.saturation_value = 0.0
    m.brightness_value = 0.0
    m.invert_hue = False
    m.connection_radius = 150.0
    m.connect_all_points = True


def select_file(m):
    # opens file chooser
    select_input("Select an image file", file_selected)


def file_selected(m, selection):
    if selection is not None:
        background_image_path = str(selection)
        print(background_image_path)
        m.background_image = load_image(background_image_path)


def select_file_load_points(m):
    # opens file chooser
    select_input("Select Text File with Point Information", load_point_path_selected)


def load_point_path_selected(m, selection):
    if selection is not None:
        load_points_path = str(selection)
        point_file = open(load_points_path)
        point_strings = point_file.read().splitlines()
        point_file.close()

        m.point_count = 0
        m.point_list.clear()
        for i in range(len(point_strings)):
            pt = point_strings[i].split(" ")
            if len(pt) == 2:
                m.point_list.append(Vec3(float(pt[0]), float(pt[1]), 1))
                m.point_count += 1
            elif len(pt) == 3:
                m.point_list.append(Vec3(float(pt[0]), float(pt[1]), float(pt[2])))
                m.point_count += 1
        m.i1 = 0


def select_file_save_points(m):
    # opens file chooser
    select_output("Save Points as Text File", save_point_path_selected)


def save_point_path_selected(m, selection):
    if selection is not None:
        save_points_path = str(selection)
        if not save_points_path.endswith(".txt"):
            save_points_path += ".txt"

        point_strings = []
        for i in range(m.point_count):
            p = m.point_list[i]
            if p.z > 0:
                point_strings.append(str(p.x) + " " + str(p.y) + " " + str(p.z))
            else:
                point_strings.append(str(p.x) + " " + str(p.y) + " " + str(1))
        point_file = open(save_points_path, "w")
        point_file.write("\n".join(point_strings))
        point_file.close()


def key_pressed(m):
    if key == "s" or key == "S":
        m.save_one_frame = True

    if key_code == BACKSPACE:
        m.point_count -= 1
        m.point_count = max(m.point_count, 0)
        if len(m.point_list) > 0:
            del m.point_list[m.point_count]
        m.i1 = 0

    if key_code == SHIFT:
        m.shift_down = True

    if key == "e" or key == "E":
        select_file_save_points(m)
    if key == "i" or key == "I":
        select_file_load_points(m)


def key_released(m):
    if m.shift_down:
        m.shift_down = False
        m.i1 = 0


def mouse_pressed(m):
    if mouse_button == LEFT:
        m.drawing = True
    if mouse_button == RIGHT:
        m.dragging = True
        m.click_x = mouse_x
        m.click_y = mouse_y
        m.click_offset_x = m.offset_x
        m.click_offset_y = m.offset_y


def mouse_released(m):
    m.drawing = False
    if m.dragging:
        m.dragging = False
        m.i1 = 0


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
