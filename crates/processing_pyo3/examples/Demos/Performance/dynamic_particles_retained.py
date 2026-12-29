# Dynamic Particles Retained
#
# 10000 fading sprites emitted from the mouse. The particles live in a GPU
# particle system (the retained equivalent of the PShape group): the CPU
# updates their positions and tints and uploads them once per frame.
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

        self.particle_system = create_particles(npart_total, attributes=[Attribute.position(), Attribute.color()])
        # Each particle's tint comes from the color buffer (the setTint of the original)
        self.mat = create_material(unlit=True, albedo=self.particle_system.buffer("color"))

        # The sprite quad every particle is drawn with
        self.quad = create_geometry(topology=TRIANGLES)

        self.positions = []
        self.velocities = []
        self.lifetimes = []
        self.tints = []

        self.fcount = 0
        self.lastm = 0
        self.frate = 0


def setup():
    size(640, 480)
    mode_3d()
    frame_rate(120)

    model = Model()

    model.quad.uv(0, 0)
    model.quad.vertex(-part_size / 2, -part_size / 2, 0)
    model.quad.uv(1, 0)
    model.quad.vertex(+part_size / 2, -part_size / 2, 0)
    model.quad.uv(1, 1)
    model.quad.vertex(+part_size / 2, +part_size / 2, 0)
    model.quad.uv(0, 1)
    model.quad.vertex(-part_size / 2, +part_size / 2, 0)
    for i in (0, 1, 2, 0, 2, 3):
        model.quad.index(i)

    init_positions(model.positions, model.tints)
    init_velocities(model.velocities)
    init_lifetimes(model.lifetimes)

    return model


def draw(model):
    background(0.0)

    positions = model.positions
    velocities = model.velocities
    lifetimes = model.lifetimes
    tints = model.tints
    for n in range(npart_total):
        lifetimes[n] += 1
        if lifetimes[n] == part_lifetime:
            lifetimes[n] = 0

        if 0 <= lifetimes[n]:
            opacity = 1.0 - lifetimes[n] / part_lifetime
            tints[n] = [1.0, 1.0, 1.0, opacity]

            if lifetimes[n] == 0:
                # Re-spawn dead particle (the 3D origin is the canvas center)
                positions[n] = [mouse_x - width / 2, mouse_y - height / 2, 0.0]
                angle = random(0, TWO_PI)
                s = random(0.5 * speed, 0.5 * speed)
                velocities[n].x = s * cos(angle)
                velocities[n].y = s * sin(angle)
            else:
                positions[n][0] += velocities[n].x
                positions[n][1] += velocities[n].y
                velocities[n].y += gravity
        else:
            tints[n] = [0.0, 0.0, 0.0, 0.0]

    model.particle_system.buffer("position").write(positions)
    model.particle_system.buffer("color").write(tints)

    no_stroke()
    material(model.mat)
    texture(model.sprite)
    particles(model.particle_system, model.quad)
    no_texture()

    model.fcount += 1
    m = millis()
    if m - model.lastm > 1000 * fint:
        model.frate = model.fcount / fint
        model.fcount = 0
        model.lastm = m
        print("fps: " + str(model.frate))
    window_title("fps: " + str(model.frate))


def init_positions(positions, tints):
    for n in range(npart_total):
        # Parked far away until the particle is born
        positions.append([0.0, 0.0, -100000.0])
        tints.append([0.0, 0.0, 0.0, 0.0])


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
