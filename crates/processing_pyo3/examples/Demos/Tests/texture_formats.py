"""Images and graphics in each texture format. Top row: the same numbers stored in ten image formats, gray for the four-channel ones, red for one channel, red and green for two. Middle row: the same drawing in a graphics of each format. Bottom row: the logo stored as sRGB and as plain 8-bit, which is paler."""
from processing_py import *

FORMATS = [RGBA8_SRGB, RGBA8, RGBA16F, RGBA32F, R8, RG8, R16F, RG16F, R32F, RG32F]

images = []
canvases = []
logos = []


def setup():
    size(570, 210)
    for fmt in FORMATS:
        images.append(create_image(16, 16, format=fmt))
        canvases.append(create_graphics(50, 50, format=fmt))
    logos.append(load_image("images/logo.png"))
    logos.append(load_image("images/logo.png", format=RGBA8))


def draw():
    background(40)

    if frame_count == 1:
        values = []
        for y in range(16):
            for x in range(16):
                values.append((x / 15, y / 15))
        for img in images:
            img.update_pixels(values)

    for i, img in enumerate(images):
        image(img, 10 + i * 55, 10, 50, 50)

    for i, g in enumerate(canvases):
        g.begin_draw()
        g.background(128)
        g.no_stroke()
        g.fill(255, 128, 0)
        g.rect(5, 5, 20, 20)
        g.fill(0, 255, 255, 128)
        g.ellipse(30, 30, 30, 30)
        g.end_draw()
        for y in range(4):
            for x in range(4):
                g.set(42 + x, 4 + y, 1.0, 1.0, 1.0)
        image(g, 10 + i * 55, 70)

    image(logos[0], 10, 130, 70, 70)
    image(logos[1], 90, 130, 70, 70)


run()
