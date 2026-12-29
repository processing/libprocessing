"""A slow paper texture and a blur of it, each redrawn only when what it uses changes.

Move the mouse with the button held to change the blur. Press a key for a new paper color.
"""
from processing_py import *
from random import choice, uniform

blur_amount = 4
paper_color = (232, 222, 200)


@lazy
def paper(tone, grain):
    g = create_graphics(width, height)
    g.begin_draw()
    g.background(*tone)
    g.no_stroke()
    for i in range(grain):
        shade = uniform(0, 60)
        g.fill(shade, shade, shade, 40)
        g.circle(uniform(0, width), uniform(0, height), uniform(1, 5))
    g.end_draw()
    return g


@lazy
def softened(source, radius):
    g = create_graphics(width, height)
    g.begin_draw()
    g.image(source, 0, 0)
    g.filter(BLUR, radius)
    g.end_draw()
    return g


def setup():
    size(800, 600)


def draw():
    global blur_amount
    if mouse_is_pressed:
        blur_amount = int(mouse_x / width * 20) + 1

    image(softened(paper(paper_color, 4000), blur_amount), 0, 0)

    no_stroke()
    fill(200, 60, 40)
    circle(width / 2 + cos(elapsed_time) * 200, height / 2 + sin(elapsed_time) * 150, 80)


def key_pressed():
    global paper_color
    paper_color = choice([(232, 222, 200), (200, 220, 232), (225, 205, 215)])


run()
