# Shape Transform
# by Ira Greenberg.
#
# Illustrates the geometric relationship
# between Cube, Pyramid, Cone and
# Cylinder 3D primitives.
#
# Instructions:
# Up Arrow - increases points
# Down Arrow - decreases points
# 'p' key toggles between cube/pyramid
from processing_py import *

radius = 99
angle_inc = PI / 300.0


class Model:
    def __init__(self):
        self.pts = 4
        self.cylinder_length = 95
        self.is_pyramid = False

        self.tube = None
        self.ends = None


def setup():
    size(640, 360)
    mode_3d()
    no_stroke()
    roughness(0.6)
    m = Model()
    build_shape(m)
    return m


def draw(m):
    lights()
    background(0.67, 0.37, 0.37)
    fill(1.0, 0.78, 0.78)
    rotate_x(frame_count * angle_inc)
    rotate_y(frame_count * angle_inc)
    rotate_z(frame_count * angle_inc)
    draw_geometry(m.tube)
    draw_geometry(m.ends)


# The mesh only changes with the keys, so it is rebuilt on key presses
def build_shape(m):
    # initialize vertex arrays
    vertices = [[], []]

    # fill arrays
    for i in range(2):
        angle = 0
        for j in range(m.pts + 1):
            v = Vec3(0, 0, 0)
            if m.is_pyramid:
                if i == 1:
                    v.x = 0
                    v.y = 0
                else:
                    v.x = cos(radians(angle)) * radius
                    v.y = sin(radians(angle)) * radius
            else:
                v.x = cos(radians(angle)) * radius
                v.y = sin(radians(angle)) * radius
            v.z = m.cylinder_length
            vertices[i].append(v)
            angle += 360.0 / m.pts
        m.cylinder_length *= -1

    # build cylinder tube
    m.tube = create_geometry(topology=TRIANGLES)
    for j in range(m.pts):
        add_quad(m.tube, vertices[0][j], vertices[1][j], vertices[1][j + 1], vertices[0][j + 1])

    # build cylinder ends as fans; the two ends face opposite ways
    m.ends = create_geometry(topology=TRIANGLES)
    for j in range(1, m.pts - 1):
        add_triangle(m.ends, vertices[0][0], vertices[0][j], vertices[0][j + 1])
        add_triangle(m.ends, vertices[1][0], vertices[1][j + 1], vertices[1][j])


# Adds a flat-shaded triangle: lit geometry needs a normal per vertex
def add_triangle(g, a, b, c):
    n = (b - a).cross(c - a)
    n = n.normalized()
    g.normal(n.x, n.y, n.z)
    g.vertex(a.x, a.y, a.z)
    g.vertex(b.x, b.y, b.z)
    g.vertex(c.x, c.y, c.z)


def add_quad(g, a, b, c, d):
    add_triangle(g, a, b, c)
    add_triangle(g, a, c, d)


# up/down arrow keys control
# polygon detail.
def key_pressed(m):
    if key is None:
        # pts
        if key_code == UP_ARROW:
            if m.pts < 90:
                m.pts += 1
        elif key_code == DOWN_ARROW:
            if m.pts > 4:
                m.pts -= 1
    if key == "p":
        if m.is_pyramid:
            m.is_pyramid = False
        else:
            m.is_pyramid = True
    build_shape(m)


run()
