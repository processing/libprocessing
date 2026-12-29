# Static Particles Retained
#
# 50000 textured sprites at fixed random positions, built once into a
# single geometry and drawn with one call per frame.
from processing_py import *

npart_total = 50000
part_size = 20

fint = 3


class Model:
    def __init__(self):
        self.sprite = load_image("data/sprite.png")
        self.particles_geom = create_geometry(topology=TRIANGLES)

        self.fcount = 0
        self.lastm = 0
        self.frate = 0


def setup():
    size(800, 600)
    mode_3d()
    frame_rate(60)

    model = Model()

    for n in range(npart_total):
        cx = random(-500, +500)
        cy = random(-500, +500)
        cz = random(-500, +500)

        # One textured quad (two triangles) per particle
        base = 4 * n
        model.particles_geom.uv(0, 0)
        model.particles_geom.vertex(cx - part_size / 2, cy - part_size / 2, cz)
        model.particles_geom.uv(1, 0)
        model.particles_geom.vertex(cx + part_size / 2, cy - part_size / 2, cz)
        model.particles_geom.uv(1, 1)
        model.particles_geom.vertex(cx + part_size / 2, cy + part_size / 2, cz)
        model.particles_geom.uv(0, 1)
        model.particles_geom.vertex(cx - part_size / 2, cy + part_size / 2, cz)
        for i in (0, 1, 2, 0, 2, 3):
            model.particles_geom.index(base + i)

    return model


def draw(model):
    background(0.0)

    rotate_y(frame_count * 0.01)

    no_stroke()
    tint(1.0)
    texture(model.sprite)
    draw_geometry(model.particles_geom)
    no_texture()

    model.fcount += 1
    m = millis()
    if m - model.lastm > 1000 * fint:
        model.frate = model.fcount / fint
        model.fcount = 0
        model.lastm = m
        print("fps: " + str(model.frate))
    window_title("fps: " + str(model.frate))


run()
