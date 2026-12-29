# Dynamic Particles Immediate
#
# 10000 fading sprites emitted from the mouse, each drawn with its own
# tinted image() call every frame.
from processing_py import *

npart_total = 10000
npart_per_frame = 25
speed = 1.0
gravity = 0.05
part_size = 20

part_lifetime = npart_total // npart_per_frame

fint = 3


class Model:
    def __init__(self):
        self.sprite = load_image("data/sprite.png")

        self.positions = []
        self.velocities = []
        self.lifetimes = []

        self.fcount = 0
        self.lastm = 0
        self.frate = 0


def setup():
    size(640, 480)
    mode_3d()
    frame_rate(120)

    model = Model()

    init_positions(model.positions)
    init_velocities(model.velocities)
    init_lifetimes(model.lifetimes)

    return model


def draw(model):
    background(0.0)

    sprite = model.sprite
    positions = model.positions
    velocities = model.velocities
    lifetimes = model.lifetimes
    for n in range(npart_total):
        lifetimes[n] += 1
        if lifetimes[n] == part_lifetime:
            lifetimes[n] = 0

        if 0 <= lifetimes[n]:
            opacity = 1.0 - lifetimes[n] / part_lifetime

            if lifetimes[n] == 0:
                # Re-spawn dead particle (the 3D origin is the canvas center)
                positions[n].x = mouse_x - width / 2
                positions[n].y = mouse_y - height / 2

                angle = random(0, TWO_PI)
                s = random(0.5 * speed, 0.5 * speed)
                velocities[n].x = s * cos(angle)
                velocities[n].y = s * sin(angle)
            else:
                positions[n].x += velocities[n].x
                positions[n].y += velocities[n].y

                velocities[n].y += gravity
            draw_particle(sprite, positions[n], opacity)

    model.fcount += 1
    m = millis()
    if m - model.lastm > 1000 * fint:
        model.frate = model.fcount / fint
        model.fcount = 0
        model.lastm = m
        print("fps: " + str(model.frate))
    window_title("fps: " + str(model.frate))


def draw_particle(sprite, center, opacity):
    no_stroke()
    tint(1.0, opacity)
    image(sprite, center.x - part_size / 2, center.y - part_size / 2, part_size, part_size)


def init_positions(positions):
    for n in range(npart_total):
        positions.append(Vec2())


def init_velocities(velocities):
    for n in range(npart_total):
        velocities.append(Vec2())


def init_lifetimes(lifetimes):
    # Initializing particles with negative lifetimes so they are added
    # progressively into the screen during the first frames of the sketch
    t = -1
    for n in range(npart_total):
        if n % npart_per_frame == 0:
            t += 1
        lifetimes.append(-t)


run()
