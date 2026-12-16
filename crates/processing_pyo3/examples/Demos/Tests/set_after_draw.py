"""Pixels and buffer elements set between draws: red, then a blue band, then blue and green bands; a flat grid, then raised columns."""
from processing_py import *

N = 8
img = None
p = None
position = None


def setup():
    global img, p, position
    size(400, 400)
    img = create_image(16, 16)
    p = create_particles(N * N, attributes=[Attribute.position()])
    position = p.buffer("position")


def draw():
    background(40)
    no_stroke()

    img.update_pixels([color(255, 0, 0)] * (img.width * img.height))
    image(img, 20, 40, 100, 100)
    for y in range(img.height):
        for x in range(img.width):
            if abs(x - y) < 3:
                img.set(x, y, color(0, 0, 255))
    image(img, 150, 40, 100, 100)
    for y in range(img.height):
        for x in range(img.width):
            if abs(x + y - (img.width - 1)) < 2:
                img.set(x, y, color(0, 255, 0))
    image(img, 280, 40, 100, 100)

    stroke(255)
    stroke_weight(4)
    position.write([[60 + (i % N) * 12, 230 + (i // N) * 12, 0.0] for i in range(N * N)])
    particles(p)
    for i in range(N * N):
        x, y, z = position[i]
        if i % 2 == 0:
            y = y - 6
        position[i] = [x + 200, y, z]
    particles(p)


run()
