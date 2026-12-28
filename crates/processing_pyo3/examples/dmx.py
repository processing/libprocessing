"""Send 32 RGB pixels to a local Art-Net receiver on universe 0."""
from processing_py import *
from processing_py.dmx import ArtNet


def setup():
    global lights
    size(640, 120)
    frame_rate(30)
    no_stroke()
    lights = ArtNet("127.0.0.1")


def draw():
    background(0)
    for i in range(32):
        t = noise(i * 0.15, elapsed_time)
        r, g, b = int(255 * t), 48, int(255 * (1 - t))
        lights.write(1 + i * 3, [r, g, b])
        fill(r, g, b)
        circle(10 + 20 * i, 60, 16)

    lights.send()


run()
