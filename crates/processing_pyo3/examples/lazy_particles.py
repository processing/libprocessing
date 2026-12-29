"""A swarm that is rebuilt only when its size changes, and drifts in between.

Press a key to change the number of particles.
"""
from processing_py import *
from random import uniform

count = 2000
dot = None


@lazy
def swarm(count):
    p = create_particles(count)
    p.buffer("position").write(
        [[uniform(-5, 5), uniform(-5, 5), uniform(-5, 5)] for i in range(count)]
    )
    return p


def setup():
    global dot
    size(900, 700)
    mode_3d()
    dot = Geometry.sphere(0.06, 8, 6)


def draw():
    camera_position(0.0, 0.0, 18.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(15, 15, 20)
    lights()

    p = swarm(count)
    p.apply(NOISE, scale=0.25, strength=0.02, time=elapsed_time * 0.5)

    fill(240, 180, 90)
    particles(p, dot)


def key_pressed():
    global count
    count = 500 if count == 2000 else 2000


run()
