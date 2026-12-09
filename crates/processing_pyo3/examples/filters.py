# Filters.
#
# The same picture drawn nine times, each through a different filter().
# Top row: no filter, INVERT, GRAY.
# Middle row: THRESHOLD, POSTERIZE, BLUR.
# Bottom row: THRESHOLD on the red channel, with LESS, and with a soft edge.
#
# A filter works on the values stored in the pixels, so the THRESHOLD level
# is a plain number that is compared with those values as it is.
from processing_py import *

panels = []


def draw_picture(g):
    g.begin_draw()
    g.no_stroke()
    # a ramp from black to white
    for x in range(240):
        g.fill(x / 240)
        g.rect(x, 0, 1, 60)
    # three colored bars
    g.fill(200, 100, 50)
    g.rect(0, 60, 80, 100)
    g.fill(50, 160, 220)
    g.rect(80, 60, 80, 100)
    g.fill(120, 200, 80)
    g.rect(160, 60, 80, 100)


def setup():
    size(800, 590)

    for i in range(9):
        g = create_graphics(240, 160)
        draw_picture(g)
        if i == 1:
            g.filter(INVERT)
        if i == 2:
            g.filter(GRAY)
        if i == 3:
            g.filter(THRESHOLD, 0.5)
        if i == 4:
            g.filter(POSTERIZE, 4)
        if i == 5:
            g.filter(BLUR, 4)
        if i == 6:
            g.filter(THRESHOLD, 0.5, channel=RED)
        if i == 7:
            g.filter(THRESHOLD, 0.5, compare=LESS)
        if i == 8:
            g.filter(THRESHOLD, 0.5, soften=0.5)
        g.end_draw()
        panels.append(g)


def draw():
    background(40)
    for i in range(9):
        x = 20 + (i % 3) * 260
        y = 20 + (i // 3) * 190
        image(panels[i], x, y)


run()
