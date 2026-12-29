# M_4_3_01_TOOL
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

# play around with a 2d grid of nodes and draw them in different ways
#
# MOUSE
# left click          : apply attractor force (repulsion)
# shift + left click  : apply attractor force (attraction)
# right click + drag  : move canvas
#
# KEYS
# 1-9                 : choose layer to affect
# 0                   : affect all layers
# space               : freeze all
# r                   : reset grid points
# s                   : save png
#
# The controlP5 panel of the original is not ported; its sliders and toggles
# are the variables below (reset() sets them to the start values), and its
# preset buttons are the functions reset(), set1(), set2(), set3() and set4(),
# which can be called at the end of setup().
from datetime import datetime

from processing_py import *


# Node class of the generativedesign library
class Node:

    def __init__(self, the_x=0, the_y=0, the_z=0):
        self.x = the_x
        self.y = the_y
        self.z = the_z

        # ------   properties ------
        # if needed, an ID for the node
        self.id = ""
        self.diameter = 0

        self.min_x = -float("inf")
        self.max_x = float("inf")
        self.min_y = -float("inf")
        self.max_y = float("inf")
        self.min_z = -float("inf")
        self.max_z = float("inf")

        self.velocity = Vec3()
        self.p_velocity = Vec3()
        self.max_velocity = 10

        self.damping = 0.5
        # radius of impact
        self.radius = 200
        # strength: positive for attraction, negative for repulsion (default for Nodes)
        self.strength = -1
        # parameter that influences the form of the function
        self.ramp = 1.0

    # ------ calculate attraction ------
    def attract_nodes(self, the_nodes):
        # attraction or repulsion part
        for i in range(len(the_nodes)):
            other_node = the_nodes[i]
            # stop when empty
            if other_node == None:
                break
            # not with itself
            if other_node == self:
                continue

            self.attract(other_node)

    def attract(self, the_node):
        d = dist(self.x, self.y, self.z, the_node.x, the_node.y, the_node.z)

        if d > 0 and d < self.radius:
            s = pow(d / self.radius, 1 / self.ramp)
            f = s * 9 * self.strength * (1 / (s + 1) + ((s - 3) / 4)) / d
            df = Vec3(self.x - the_node.x, self.y - the_node.y, self.z - the_node.z)
            df *= f

            the_node.velocity.x += df.x
            the_node.velocity.y += df.y
            the_node.velocity.z += df.z

    # ------ update positions ------
    def update(self, the_lock_x=False, the_lock_y=False, the_lock_z=False):

        self.velocity = self.velocity.limited(self.max_velocity)

        self.p_velocity = self.velocity.copy()

        if not the_lock_x:
            self.x += self.velocity.x
        if not the_lock_y:
            self.y += self.velocity.y
        if not the_lock_z:
            self.z += self.velocity.z

        if self.x < self.min_x:
            self.x = self.min_x - (self.x - self.min_x)
            self.velocity.x = -self.velocity.x
        if self.x > self.max_x:
            self.x = self.max_x - (self.x - self.max_x)
            self.velocity.x = -self.velocity.x

        if self.y < self.min_y:
            self.y = self.min_y - (self.y - self.min_y)
            self.velocity.y = -self.velocity.y
        if self.y > self.max_y:
            self.y = self.max_y - (self.y - self.max_y)
            self.velocity.y = -self.velocity.y

        if self.z < self.min_z:
            self.z = self.min_z - (self.z - self.min_z)
            self.velocity.z = -self.velocity.z
        if self.z > self.max_z:
            self.z = self.max_z - (self.z - self.max_z)
            self.velocity.z = -self.velocity.z

        self.velocity *= 1 - self.damping

    # ------ getters and setters ------
    def set_id(self, the_id):
        self.id = the_id

    def set_boundary(self, the_min_x, the_min_y, the_max_x, the_max_y):
        self.min_x = the_min_x
        self.max_x = the_max_x
        self.min_y = the_min_y
        self.max_y = the_max_y

    def set_damping(self, the_damping):
        self.damping = the_damping

    def set_radius(self, the_radius):
        self.radius = the_radius

    def set_strength(self, the_strength):
        self.strength = the_strength


# Attractor class of the generativedesign library
class Attractor:

    # attractor modes
    BASIC = 0
    SMOOTH = 1
    TWIRL = 2

    def __init__(self, the_x=0, the_y=0, the_z=0):
        # position
        self.x = the_x
        self.y = the_y
        self.z = the_z

        self.mode = Attractor.BASIC

        # radius of impact
        self.radius = 200
        # strength: positive for attraction, negative for repulsion
        self.strength = 1
        # parameter that influences the form of the function
        self.ramp = 0.5  # 0.01 - 0.99

    # ------ rotate position around origin ------
    def rotate_x(self, the_angle):
        newy = self.y * cos(the_angle) - self.z * sin(the_angle)
        newz = self.y * sin(the_angle) + self.z * cos(the_angle)
        self.y = newy
        self.z = newz

    def rotate_y(self, the_angle):
        newx = self.x * cos(-the_angle) - self.z * sin(-the_angle)
        newz = self.x * sin(-the_angle) + self.z * cos(-the_angle)
        self.x = newx
        self.z = newz

    # ------ calculate attraction ------
    def attract(self, the_node):
        # calculate distance
        dx = self.x - the_node.x
        dy = self.y - the_node.y
        dz = self.z - the_node.z
        d = mag(dx, dy, dz)
        f = 0

        if self.mode == Attractor.BASIC:
            if d > 0 and d < self.radius:
                # calculate force
                s = d / self.radius
                f = (1 / pow(s, 0.5 * self.ramp) - 1)
                f = self.strength * f / self.radius
        else:
            if d > 0 and d < self.radius:
                # calculate force
                s = pow(d / self.radius, 1 / self.ramp)
                f = s * 9 * self.strength * (1 / (s + 1) + ((s - 3) / 4)) / d

        # apply force to node velocity
        if self.mode != Attractor.TWIRL:
            the_node.velocity.x += dx * f
            the_node.velocity.y += dy * f
            the_node.velocity.z += dz * f
        else:
            # swapping of dx and dy makes the twirl
            the_node.velocity.x += dy * f
            the_node.velocity.y -= dx * f
            the_node.velocity.z += dz * f

    # ------ getters and setters ------
    def set_mode(self, the_mode):
        self.mode = the_mode


# ------ initial parameters and declarations ------

default_colors = [color(0.0)]

max_count = 150


class Model:
    def __init__(self):
        self.colors = None
        self.act_layer = 0

        self.freeze = False

        self.x_count = 0  # slider 0 - max_count
        self.y_count = 0  # slider 0 - max_count
        self.layer_count = 0  # slider 1 - 9
        self.old_x_count = 0
        self.old_y_count = 0
        self.old_layer_count = 0
        self.grid_step_x = 0  # slider 1 - 100
        self.grid_step_y = 0  # slider 1 - 100
        self.old_grid_step_x = 0
        self.old_grid_step_y = 0

        self.attractor_smooth = True  # toggle "attractor function normal"
        self.attractor_twirl = False  # toggle "attractor function twirl"
        self.attractor_radius = 150  # slider 1 - 1000
        self.attractor_strength = 3  # slider 0 - 10
        self.attractor_ramp = 1  # slider 0.1 - 3
        self.node_damping = 0.1  # slider 0 - 1

        self.invert_background = False  # toggle
        self.line_weight = 1  # slider 1 - 20
        self.line_alpha = 50  # slider 0 - 100
        self.draw_x = True  # toggle
        self.draw_y = False  # toggle
        self.lock_x = True  # toggle
        self.lock_y = False  # toggle

        self.draw_lines = True  # toggle
        self.draw_curves = False  # toggle

        # nodes array
        self.nodes = []
        for iz in range(9):
            layer = []
            for iy in range(max_count * 2 + 1):
                layer.append([None] * (max_count * 2 + 1))
            self.nodes.append(layer)

        # attraktor
        self.my_attractor = Attractor()
        self.my_attractor.set_mode(Attractor.SMOOTH)

        # ------ mouse interaction ------

        self.dragging = False
        self.offset_x = 0
        self.offset_y = 0
        self.click_x = 0
        self.click_y = 0
        self.click_offset_x = 0
        self.click_offset_y = 0
        self.mouse_in_window = False

        # ------ image output ------

        self.save_one_frame = False


def setup():
    size(1000, 1000)

    # make window resizable
    window_resizable(True)

    m = Model()

    # init grid
    reset(m)

    frame_rate(30)

    return m


def draw(m):
    # ------ white/black background ------

    bg_color = color(1.0)
    circle_color = color(0.0)
    if m.invert_background:
        bg_color = color(0.0)
        circle_color = color(1.0)
    background(bg_color)

    # ------ setup drawing style ------

    no_fill()
    stroke(0.0, 1.0)
    stroke_weight(m.line_weight)

    # ------ canvas dragging ------

    if m.dragging:
        m.offset_x = m.click_offset_x + (mouse_x - m.click_x)
        m.offset_y = m.click_offset_y + (mouse_y - m.click_y)

    # ------ set view ------

    push_matrix()
    translate(width / 2 + m.offset_x, height / 2 + m.offset_y)

    # ------ set parameters ------

    if m.x_count != m.old_x_count or m.y_count != m.old_y_count or m.layer_count != m.old_layer_count:
        m.old_x_count = m.x_count
        m.old_y_count = m.y_count
        m.old_layer_count = m.layer_count

    if m.nodes[0][0][0].damping != m.node_damping:
        # tell all nodes the new damping values
        update_damping(m)

    if m.attractor_smooth:
        m.my_attractor.set_mode(Attractor.SMOOTH)
    else:
        m.my_attractor.set_mode(Attractor.TWIRL)

    m.my_attractor.radius = m.attractor_radius
    m.my_attractor.ramp = m.attractor_ramp
    if mouse_is_pressed and mouse_button == LEFT:
        if not key_is_pressed:
            # attraction, if left click
            m.my_attractor.strength = -m.attractor_strength
        elif key_is_pressed and key_code == SHIFT:
            # repulsion, if shift + left click
            m.my_attractor.strength = m.attractor_strength
    else:
        # otherwise no attraction or repulsion
        m.my_attractor.strength = 0

    # set attractor at the mouse position
    m.my_attractor.x = (mouse_x - width / 2 - m.offset_x)
    m.my_attractor.y = (mouse_y - height / 2 - m.offset_y)
    m.my_attractor.z = 0

    # ------ attract and update node positions ------

    for iz in range(m.layer_count):
        if iz == m.act_layer or m.act_layer == (-1):
            for iy in range(max_count - m.y_count, max_count + m.y_count + 1):
                for ix in range(max_count - m.x_count, max_count + m.x_count + 1):
                    m.my_attractor.attract(m.nodes[iz][iy][ix])
                    m.nodes[iz][iy][ix].update(m.lock_x, m.lock_y, False)

    # ------ draw lines ------

    line_drawn = False

    # x
    if m.draw_x and m.x_count > 0:
        for iz in range(m.layer_count - 1, -1, -1):
            c = m.colors[iz % len(m.colors)]
            stroke(red(c), green(c), blue(c), m.line_alpha / 100)
            for iy in range(max_count - m.y_count, max_count + m.y_count + 1):
                draw_line(m.nodes[iz][iy], m.x_count, m.draw_curves)
        line_drawn = True

    # y
    if m.draw_y and m.y_count > 0:
        for iz in range(m.layer_count - 1, -1, -1):
            c = m.colors[iz % len(m.colors)]
            stroke(red(c), green(c), blue(c), m.line_alpha / 100)
            for ix in range(max_count - m.x_count, max_count + m.x_count + 1):
                pts = [None] * (max_count * 2 + 1)
                ii = 0
                for iy in range(max_count * 2 + 1):
                    pts[ii] = m.nodes[iz][iy][ix]
                    ii += 1
                draw_line(pts, m.y_count, m.draw_curves)
        line_drawn = True

    # if no lines were drawn, draw dots
    if not line_drawn:
        for iz in range(m.layer_count - 1, -1, -1):
            c = m.colors[iz % len(m.colors)]
            stroke(red(c), green(c), blue(c), m.line_alpha / 100)
            for iy in range(max_count - m.y_count, max_count + m.y_count + 1):
                for ix in range(max_count - m.x_count, max_count + m.x_count + 1):
                    n = m.nodes[iz][iy][ix]
                    point(n.x, n.y)

    pop_matrix()

    # ------ draw attractor radius ------

    if m.mouse_in_window and not m.save_one_frame:
        no_fill()
        stroke_weight(1)
        stroke(circle_color.with_alpha(0.2))
        ellipse(mouse_x, mouse_y, m.my_attractor.radius * 2, m.my_attractor.radius * 2)

    # ------ image output ------

    if m.save_one_frame:
        save_frame(timestamp() + ".png")
        m.save_one_frame = False


# ------ subroutines ------

def draw_line(points, len_, curves):
    # this funktion draws a line from an array of nodes
    # len_   : number of points to each side of the center index of the array
    #          example: array-length=21, len_=5 -> points[5] to points[15] will be drawn
    # curves : if true, points will be connected with curves (a bit like curve_vertex,
    #          not as accurate, but faster)

    d1 = Vec2()
    d2 = Vec2()

    # first and last index to be drawn
    i1 = (len(points) - 1) // 2 - len_
    i2 = (len(points) - 1) // 2 + len_

    # draw first point
    begin_shape()
    vertex(points[i1].x, points[i1].y)
    q0 = 0.5

    for i in range(i1 + 1, i2 + 1):
        if curves:
            if i < i2:
                # distance to previous and next point
                l1 = dist(points[i].x, points[i].y, points[i - 1].x, points[i - 1].y)
                l2 = dist(points[i].x, points[i].y, points[i + 1].x, points[i + 1].y)
                # vector form previous to next point
                d2 = Vec2(points[i + 1].x - points[i - 1].x, points[i + 1].y - points[i - 1].y)
                # shortening of this vector
                d2 *= 0.333
                # how to distribute d2 to the anchors
                q1 = l1 / (l1 + l2)
                q2 = l2 / (l1 + l2)
            else:
                # special handling for the last index
                l1 = dist(points[i].x, points[i].y, points[i - 1].x, points[i - 1].y)
                l2 = 0
                d2 = Vec2(0, 0)
                q1 = l1 / (l1 + l2)
                q2 = 0
            # draw bezier_vertex
            bezier_vertex(points[i - 1].x + d1.x * q0, points[i - 1].y + d1.y * q0,
                          points[i].x - d2.x * q1, points[i].y - d2.y * q1,
                          points[i].x, points[i].y)
            # remember d2 and q2 for the next iteration
            d1 = d2.copy()
            q0 = q2
        else:
            vertex(points[i].x, points[i].y)

    end_shape()


def init_grid(m):
    for iz in range(9):
        for iy in range(max_count * 2 + 1):
            for ix in range(max_count * 2 + 1):
                x_pos = (ix - max_count) * m.grid_step_x
                y_pos = (iy - max_count) * m.grid_step_y

                if m.nodes[iz][iy][ix] == None:
                    n = Node(x_pos, y_pos, 0)
                    n.min_x = -20000
                    n.max_x = 20000
                    n.min_y = -20000
                    n.max_y = 20000
                    n.min_z = 0
                    n.max_z = 0
                else:
                    n = m.nodes[iz][iy][ix]
                    n.x = x_pos
                    n.y = y_pos
                    n.z = 0
                    n.velocity.x = 0
                    n.velocity.y = 0
                    n.velocity.z = 0

                n.damping = m.node_damping

                m.nodes[iz][iy][ix] = n


def scale_grid(m, the_factor_x, the_factor_y, the_factor_z):
    for iz in range(9):
        for iy in range(max_count * 2 + 1):
            for ix in range(max_count * 2 + 1):
                m.nodes[iz][iy][ix].x *= the_factor_x
                m.nodes[iz][iy][ix].y *= the_factor_y
                m.nodes[iz][iy][ix].z *= the_factor_z


def update_damping(m):
    for iz in range(9):
        for iy in range(max_count * 2 + 1):
            for ix in range(max_count * 2 + 1):
                m.nodes[iz][iy][ix].damping = m.node_damping


# ------ functions for reset and presets ------

def reset(m):
    m.colors = default_colors
    set_paras(m, 60, 150, 1, 10, 2, 250, 3, 1, 0.05, False, 1, 50, True, False, False, False, True, False)

    init_grid(m)

    m.offset_x = 0
    m.offset_y = 0

    set_act_layer(m, 0)


def set1(m):
    m.colors = [None] * 9
    m.colors[0] = color(0.0, 130 / 255, 164 / 255)
    m.colors[1] = color(181 / 255, 157 / 255, 0.0)
    m.colors[2] = color(45 / 255, 137 / 255, 123 / 255)
    m.colors[3] = color(90 / 255, 144 / 255, 82 / 255)
    m.colors[4] = color(135 / 255, 150 / 255, 41 / 255)
    m.colors[5] = color(22 / 255, 133 / 255, 143 / 255)
    m.colors[6] = color(67 / 255, 140 / 255, 102 / 255)
    m.colors[7] = color(112 / 255, 147 / 255, 61 / 255)
    m.colors[8] = color(158 / 255, 153 / 255, 20 / 255)

    set_paras(m, 120, 120, 2, 3, 3, 150, 3, 1, 0.1, False, 1, 50, True, False, False, False, False, False)
    init_grid(m)


def set2(m):
    m.colors = [None] * 1
    m.colors[0] = color(0.0, 130 / 255, 164 / 255)

    set_paras(m, 100, 100, 1, 4, 4, 100, 3, 1, 0.1, True, 2, 75, True, False, False, True, False, False)
    init_grid(m)


def set3(m):
    m.colors = [None] * 3
    for i in range(3):
        m.colors[i] = color(1.0)

    set_paras(m, 4, 150, 3, 70, 3.5, 400, 5, 1, 0.1, True, 1, 50, True, True, False, False, False, False)
    init_grid(m)


def set4(m):
    m.colors = [None] * 3

    m.colors[0] = hsva(273, 0.73, 0.51)
    m.colors[1] = hsva(52, 1.0, 0.71)
    m.colors[2] = hsva(192, 1.0, 0.64)

    set_paras(m, 130, 3, 3, 4, 100, 600, 3, 1, 0.1, False, 1, 50, False, True, False, False, False, False)
    init_grid(m)


def set_paras(m, the_x_count, the_y_count, the_layer_count, the_grid_step_x, the_grid_step_y,
              the_attractor_radius, the_attractor_strength, the_attractor_ramp, the_node_damping,
              the_invert_background, the_line_weigth, the_line_alpha, the_draw_x, the_draw_y, the_draw_curves, the_attractor_twirl,
              the_lock_x, the_lock_y):
    m.x_count = the_x_count
    m.y_count = the_y_count
    m.layer_count = the_layer_count
    m.act_layer = min(m.act_layer, m.layer_count - 1)
    m.old_x_count = the_x_count
    m.old_y_count = the_y_count
    m.old_layer_count = m.layer_count

    # a new grid step scales the existing grid
    m.grid_step_x = the_grid_step_x
    if m.old_grid_step_x != 0:
        scale_grid(m, m.grid_step_x / m.old_grid_step_x, 1, 1)
    m.old_grid_step_x = m.grid_step_x
    m.grid_step_y = the_grid_step_y
    if m.old_grid_step_y != 0:
        scale_grid(m, 1, m.grid_step_y / m.old_grid_step_y, 1)
    m.old_grid_step_y = m.grid_step_y

    m.attractor_radius = the_attractor_radius
    m.attractor_strength = the_attractor_strength
    m.attractor_ramp = the_attractor_ramp
    m.node_damping = the_node_damping

    m.invert_background = the_invert_background
    m.line_weight = the_line_weigth
    m.line_alpha = the_line_alpha
    m.draw_x = the_draw_x
    m.draw_y = the_draw_y

    m.lock_x = the_lock_x
    m.lock_y = the_lock_y

    the_draw_lines = not the_draw_curves
    m.draw_lines = the_draw_lines
    m.draw_curves = the_draw_curves

    the_attractor_smooth = not the_attractor_twirl
    m.attractor_smooth = the_attractor_smooth
    m.attractor_twirl = the_attractor_twirl


def set_act_layer(m, the_layer):
    m.act_layer = the_layer

    if the_layer == -1:
        print("Currently affected layer: all")
        for i in range(9):
            freeze_layer(m, i)
    else:
        print("Currently affected layer: " + str(the_layer + 1))
        freeze_layer(m, m.act_layer)


def freeze_layer(m, iz):
    for iy in range(max_count * 2 + 1):
        for ix in range(max_count * 2 + 1):
            n = m.nodes[iz][iy][ix]
            n.velocity.x = 0
            n.velocity.y = 0
            n.velocity.z = 0


# ------ key and mouse events ------

def key_pressed(m):
    if key == "r" or key == "R":
        # reset()
        init_grid(m)
    if key == "s" or key == "S":
        m.save_one_frame = True

    if key == " ":
        m.freeze = not m.freeze
        if m.freeze:
            no_loop()
        else:
            loop()

    if key != None and len(key) == 1:
        k = ord(key) - 49
        if k >= 0 and k < 9 and k < m.layer_count:
            set_act_layer(m, k)
    if key == "0":
        set_act_layer(m, -1)


def mouse_pressed(m):
    if mouse_button == RIGHT:
        m.dragging = True
        m.click_x = mouse_x
        m.click_y = mouse_y
        m.click_offset_x = m.offset_x
        m.click_offset_y = m.offset_y


def mouse_released(m):
    m.dragging = False


def mouse_entered(m):
    m.mouse_in_window = True
    loop()


def mouse_exited(m):
    m.mouse_in_window = False
    no_loop()


def timestamp():
    return datetime.now().strftime("%y%m%d_%H%M%S")


run()
