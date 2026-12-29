# Linear Image.
#
# Click and drag mouse up and down to control the signal.
# Press and hold any key to watch the scanning.
from processing_py import *


class Model:
    def __init__(self):
        self.img = load_image("data/sea.jpg")
        self.direction = 1
        self.signal = 0.0


def setup():
    size(640, 360)
    pixel_density(1)
    stroke(1.0)
    m = Model()
    flush()  # make the image's pixels readable right away
    return m


def draw(m):
    if m.signal > m.img.height - 1 or m.signal < 0:
        m.direction = m.direction * -1
    if mouse_is_pressed:
        m.signal = abs(mouse_y % m.img.height)
    else:
        m.signal += 0.3 * m.direction

    if key_is_pressed:
        image(m.img, 0, 0)
        line(0, m.signal, m.img.width, m.signal)
    else:
        px = m.img.pixels
        pixels = load_pixels()
        signal_offset = int(m.signal) * m.img.width
        for y in range(m.img.height):
            pixels[y * width:y * width + m.img.width] = px[signal_offset:signal_offset + m.img.width]
        update_pixels(pixels)


run()
