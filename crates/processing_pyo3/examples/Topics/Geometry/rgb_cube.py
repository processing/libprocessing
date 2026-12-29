# RGB Cube.
#
# The three primary colors of the additive color model are red, green, and blue.
# This RGB color cube displays smooth transitions between these colors.
from processing_py import *


class Model:
    def __init__(self):
        self.xmag = 0
        self.ymag = 0
        self.cube = build_cube()


def setup():
    size(640, 360)
    mode_3d()
    no_stroke()
    return Model()


def draw(m):
    background(0.5)

    push_matrix()
    translate(0, 0, -30)

    new_xmag = mouse_x / width * TWO_PI
    new_ymag = mouse_y / height * TWO_PI

    diff = m.xmag - new_xmag
    if abs(diff) > 0.01:
        m.xmag -= diff / 4.0

    diff = m.ymag - new_ymag
    if abs(diff) > 0.01:
        m.ymag -= diff / 4.0

    rotate_x(-m.ymag)
    rotate_y(-m.xmag)

    scale(90)
    draw_geometry(m.cube)

    pop_matrix()


# Each corner's color is its position: (x, y, z) -> (r, g, b, 1)
def build_cube():
    g = create_geometry(topology=TRIANGLES)

    g.color(0.0, 1.0, 1.0, 1.0); g.vertex(-1, 1, 1)
    g.color(1.0, 1.0, 1.0, 1.0); g.vertex(1, 1, 1)
    g.color(1.0, 0.0, 1.0, 1.0); g.vertex(1, -1, 1)
    g.color(0.0, 0.0, 1.0, 1.0); g.vertex(-1, -1, 1)

    g.color(1.0, 1.0, 1.0, 1.0); g.vertex(1, 1, 1)
    g.color(1.0, 1.0, 0.0, 1.0); g.vertex(1, 1, -1)
    g.color(1.0, 0.0, 0.0, 1.0); g.vertex(1, -1, -1)
    g.color(1.0, 0.0, 1.0, 1.0); g.vertex(1, -1, 1)

    g.color(1.0, 1.0, 0.0, 1.0); g.vertex(1, 1, -1)
    g.color(0.0, 1.0, 0.0, 1.0); g.vertex(-1, 1, -1)
    g.color(0.0, 0.0, 0.0, 1.0); g.vertex(-1, -1, -1)
    g.color(1.0, 0.0, 0.0, 1.0); g.vertex(1, -1, -1)

    g.color(0.0, 1.0, 0.0, 1.0); g.vertex(-1, 1, -1)
    g.color(0.0, 1.0, 1.0, 1.0); g.vertex(-1, 1, 1)
    g.color(0.0, 0.0, 1.0, 1.0); g.vertex(-1, -1, 1)
    g.color(0.0, 0.0, 0.0, 1.0); g.vertex(-1, -1, -1)

    g.color(0.0, 1.0, 0.0, 1.0); g.vertex(-1, 1, -1)
    g.color(1.0, 1.0, 0.0, 1.0); g.vertex(1, 1, -1)
    g.color(1.0, 1.0, 1.0, 1.0); g.vertex(1, 1, 1)
    g.color(0.0, 1.0, 1.0, 1.0); g.vertex(-1, 1, 1)

    g.color(0.0, 0.0, 0.0, 1.0); g.vertex(-1, -1, -1)
    g.color(1.0, 0.0, 0.0, 1.0); g.vertex(1, -1, -1)
    g.color(1.0, 0.0, 1.0, 1.0); g.vertex(1, -1, 1)
    g.color(0.0, 0.0, 1.0, 1.0); g.vertex(-1, -1, 1)

    # Each group of four vertices is a quad: two triangles
    for face in range(6):
        for i in (0, 1, 2, 0, 2, 3):
            g.index(face * 4 + i)
    return g


run()
