"""A filtered image keeps its pixels through a sampler change: the same checks twice, soft then hard-edged."""
from processing_py import *

inverted = None
resampled = None


def checks():
    dark, light = color(50), color(150)
    img = create_image(2, 2)
    img.update_pixels([dark, light, light, dark])
    return img


def setup():
    global inverted, resampled
    size(290, 160)
    inverted = checks()
    resampled = checks()


def draw():
    background(40)
    if frame_count == 1:
        inverted.filter(INVERT)
        resampled.filter(INVERT)
        resampled.sampler(Sampler(filter=NEAREST))
    image(inverted, 20, 20, 120, 120)
    image(resampled, 150, 20, 120, 120)


run()
