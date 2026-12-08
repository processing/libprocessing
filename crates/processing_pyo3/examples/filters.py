# Filters.
#
# The same picture drawn six times, each through a different filter().
# Top row: no filter, INVERT, GRAY. Bottom row: THRESHOLD, POSTERIZE, BLUR.
#
# A filter works on the values stored in the pixels. fill(128) does not store
# 128, it stores what that color converts to, so THRESHOLD is given a color
# here and splits at the value fill(128) stores. A plain number is compared
# with the stored values as it is.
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
    size(800, 400)

    for i in range(6):
        g = create_graphics(240, 160)
        draw_picture(g)
        if i == 1:
            g.filter(INVERT)
        if i == 2:
            g.filter(GRAY)
        if i == 3:
            g.filter(THRESHOLD, color(128))
        if i == 4:
            g.filter(POSTERIZE, 4)
        if i == 5:
            g.filter(BLUR, 4)
        g.end_draw()
        panels.append(g)


def draw():
    background(40)
    for i in range(6):
        x = 20 + (i % 3) * 260
        y = 20 + (i // 3) * 190
        image(panels[i], x, y)


run()
