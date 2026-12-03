# Mask.
#
# A material's mask discards every fragment whose alpha is below a cutoff.
# Left: a mask alone cuts a hard edge. Middle: a mask with blending cuts the
# faint part away and blends the rest. Right: a custom shader calls mask().
from processing_py import *

img = None
cutout = None
blended = None
noisy = None


def setup():
    global img, cutout, blended, noisy
    size(800, 600)
    mode_3d()

    # an image that fades from opaque at its center to transparent at its corners
    img = create_image(128, 128)
    px = []
    for y in range(128):
        for x in range(128):
            d = dist(x, y, 64, 64) / 64
            a = constrain(1.0 - d, 0.0, 1.0)
            px.append(color(1.0, 0.6, 0.1, a))
    img.update_pixels(px)

    cutout = create_material(texture=img, unlit=True)
    cutout.mask(0.5)

    blended = create_material(texture=img, unlit=True)
    blended.blend_mode(BLEND)
    blended.mask(0.5)

    shader = load_shader("shaders/mask.wesl")
    noisy = create_material(shader, color=[0.2, 0.8, 1.0, 1.0])
    noisy.mask(0.5)


def draw():
    camera_position(0.0, 0.0, 500.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(20, 30, 60)
    no_stroke()

    # a white bar behind the panels shows what each one lets through
    fill(255)
    push()
    translate(0.0, 0.0, -60.0)
    box(700.0, 40.0, 10.0)
    pop()

    # push() and pop() keep each material to its own panel
    push()
    translate(-230.0, 0.0, 0.0)
    material(cutout)
    box(180.0, 180.0, 1.0)
    pop()

    push()
    material(blended)
    box(180.0, 180.0, 1.0)
    pop()

    push()
    translate(230.0, 0.0, 0.0)
    material(noisy)
    box(180.0, 180.0, 1.0)
    pop()


run()
