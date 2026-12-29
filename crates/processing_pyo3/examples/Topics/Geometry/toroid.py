# Interactive Toroid
# by Ira Greenberg.
#
# Illustrates the geometric relationship between Toroid, Sphere, and Helix
# 3D primitives, as well as lathing principal.
#
# Instructions:
# UP arrow key pts++
# DOWN arrow key pts--
# LEFT arrow key segments--
# RIGHT arrow key segments++
# 'a' key toroid radius--
# 's' key toroid radius++
# 'z' key initial polygon radius--
# 'x' key initial polygon radius++
# 'w' key toggle wireframe/solid shading
# 'h' key toggle sphere/helix
from processing_py import *

helix_offset = 5.0


class Model:
    def __init__(self):
        self.pts = 40
        self.angle = 0
        self.radius = 60.0

        # lathe segments
        self.segments = 60
        self.lathe_radius = 100.0

        # for shaded or wireframe rendering
        self.is_wire_frame = False

        # for optional helix
        self.is_helix = False

        self.toroid = None


def setup():
    size(640, 360)
    mode_3d()
    roughness(0.6)
    m = Model()
    build_toroid(m)
    return m


def draw(m):
    # basic lighting setup
    lights()
    background(0.2, 0.25, 0.16)
    # 2 rendering styles
    # wireframe or solid
    if m.is_wire_frame:
        stroke(1.0, 1.0, 0.59)
        no_fill()
    else:
        no_stroke()
        fill(0.59, 0.76, 0.49)
    # center and spin toroid
    translate(0, 0, -100)

    rotate_x(frame_count * PI / 150)
    rotate_y(frame_count * PI / 170)
    rotate_z(frame_count * PI / 90)

    draw_geometry(m.toroid)


# The mesh only changes with the keys, so it is rebuilt on key presses
def build_toroid(m):
    # initialize point arrays
    vertices = []
    vertices2 = []

    # fill arrays
    for i in range(m.pts + 1):
        v = Vec3(0, 0, 0)
        vertices.append(v)
        vertices2.append(Vec3(0, 0, 0))
        v.x = m.lathe_radius + sin(radians(m.angle)) * m.radius
        if m.is_helix:
            v.z = cos(radians(m.angle)) * m.radius - (helix_offset * m.segments) / 2
        else:
            v.z = cos(radians(m.angle)) * m.radius
        m.angle += 360.0 / m.pts

    # build toroid: each lathe segment is a strip of quads between the
    # previous ring (vertices2) and the new one
    m.toroid = create_geometry(topology=TRIANGLES)
    lathe_angle = 0
    for i in range(m.segments + 1):
        previous = []
        current = []
        for j in range(m.pts + 1):
            if i > 0:
                previous.append(Vec3(vertices2[j].x, vertices2[j].y, vertices2[j].z))
            vertices2[j].x = cos(radians(lathe_angle)) * vertices[j].x
            vertices2[j].y = sin(radians(lathe_angle)) * vertices[j].x
            vertices2[j].z = vertices[j].z
            # optional helix offset
            if m.is_helix:
                vertices[j].z += helix_offset
            current.append(Vec3(vertices2[j].x, vertices2[j].y, vertices2[j].z))
        if i > 0:
            for j in range(m.pts):
                add_quad(m.toroid, previous[j], previous[j + 1], current[j + 1], current[j])
        # create extra rotation for helix
        if m.is_helix:
            lathe_angle += 720.0 / m.segments
        else:
            lathe_angle += 360.0 / m.segments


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


# left/right arrow keys control ellipse detail
# up/down arrow keys control segment detail.
# 'a','s' keys control lathe radius
# 'z','x' keys control ellipse radius
# 'w' key toggles between wireframe and solid
# 'h' key toggles between toroid and helix
def key_pressed(m):
    if key is None:
        # pts
        if key_code == UP_ARROW:
            if m.pts < 40:
                m.pts += 1
        elif key_code == DOWN_ARROW:
            if m.pts > 3:
                m.pts -= 1
        # extrusion length
        if key_code == LEFT_ARROW:
            if m.segments > 3:
                m.segments -= 1
        elif key_code == RIGHT_ARROW:
            if m.segments < 80:
                m.segments += 1
    # lathe radius
    if key == "a":
        if m.lathe_radius > 0:
            m.lathe_radius -= 1
    elif key == "s":
        m.lathe_radius += 1
    # ellipse radius
    if key == "z":
        if m.radius > 10:
            m.radius -= 1
    elif key == "x":
        m.radius += 1
    # wireframe
    if key == "w":
        if m.is_wire_frame:
            m.is_wire_frame = False
        else:
            m.is_wire_frame = True
    # helix
    if key == "h":
        if m.is_helix:
            m.is_helix = False
        else:
            m.is_helix = True
    build_toroid(m)


run()
