# Image operations.
#
# An image can be copied, filtered, masked and blended on its own, without
# drawing it to the canvas first.
# Top row: the picture, a gray copy, an inverted copy, a blurred copy.
# Bottom row: a mask, the picture with that mask, a region copied onto the
# picture, and a second picture blended onto it.
from processing_py import *

picture = None
gray = None
inverted = None
blurred = None
fade = None
masked = None
patched = None
blended = None


def setup():
    global picture, gray, inverted, blurred, fade, masked, patched, blended
    size(800, 400)

    # a picture: an orange disc on a blue to green gradient
    picture = create_image(128, 128)
    px = []
    for y in range(128):
        for x in range(128):
            if dist(x, y, 64, 64) < 40:
                px.append(color(1.0, 0.6, 0.1))
            else:
                px.append(color(0.1, y / 128, 1.0 - x / 128))
    picture.update_pixels(px)

    # copy() makes a new image, so the filters leave the picture alone
    gray = picture.copy()
    gray.filter(GRAY)

    inverted = picture.copy()
    inverted.filter(INVERT)

    blurred = picture.copy()
    blurred.filter(BLUR, 4)

    # a mask: white on the left fading to black on the right
    fade = create_image(128, 128)
    px = []
    for y in range(128):
        for x in range(128):
            px.append(color(1.0 - x / 128))
    fade.update_pixels(px)

    # mask() uses the brightness of the mask as the alpha of the image
    masked = picture.copy()
    masked.mask(fade)

    # copy the middle of the picture onto its top left corner
    patched = picture.copy()
    patched.copy(44, 44, 40, 40, 0, 0, 64, 64)

    # blend the gray copy onto the bottom half of the picture
    blended = picture.copy()
    blended.blend(gray, ADD, src_rect=(0, 64, 128, 64), dst_rect=(0, 64, 128, 64))


def draw():
    background(40)

    image(picture, 40, 40, 150, 150)
    image(gray, 230, 40, 150, 150)
    image(inverted, 420, 40, 150, 150)
    image(blurred, 610, 40, 150, 150)

    image(fade, 40, 210, 150, 150)
    image(masked, 230, 210, 150, 150)
    image(patched, 420, 210, 150, 150)
    image(blended, 610, 210, 150, 150)


run()
