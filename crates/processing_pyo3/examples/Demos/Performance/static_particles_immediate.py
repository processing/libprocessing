# Static Particles Immediate
#
# 50000 textured sprites at fixed random positions, each drawn with
# its own image() call every frame.
from processing_py import *

npart_total = 50000
part_size = 20

fint = 3


class Model:
    def __init__(self):
        self.sprite = load_image("data/sprite.png")

        self.positions = []

        self.fcount = 0
        self.lastm = 0
        self.frate = 0


def setup():
    size(800, 600)
    mode_3d()
    frame_rate(60)

    model = Model()

    init_positions(model.positions)

    return model


def draw(model):
    background(0.0)

    rotate_y(frame_count * 0.01)

    sprite = model.sprite
    positions = model.positions
    for n in range(npart_total):
        draw_particle(sprite, positions[n])

    model.fcount += 1
    m = millis()
    if m - model.lastm > 1000 * fint:
        model.frate = model.fcount / fint
        model.fcount = 0
        model.lastm = m
        print("fps: " + str(model.frate))
    window_title("fps: " + str(model.frate))


def draw_particle(sprite, center):
    no_stroke()
    tint(1.0)
    push_matrix()
    translate(0, 0, center.z)
    image(sprite, center.x - part_size / 2, center.y - part_size / 2, part_size, part_size)
    pop_matrix()


def init_positions(positions):
    for n in range(npart_total):
        positions.append(Vec3(random(-500, +500), random(-500, +500), random(-500, +500)))


run()
