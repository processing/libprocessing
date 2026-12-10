# Depth sorting example by Jakub Valtar
# https://github.com/JakubValtar
#
# The translucent triangles are sorted back to front while the mouse is
# not pressed (hint(ENABLE_DEPTH_SORT)).
from processing_py import *


def setup():
    size(640, 720)
    mode_3d()
    color_mode(HSB, 100, 100, 100, 100)

    frame_rate(60)


def draw():
    if not mouse_is_pressed:
        hint(ENABLE_DEPTH_SORT)
    else:
        hint(DISABLE_DEPTH_SORT)

    no_stroke()

    background(0)

    translate(0, 0, -300)
    scale(2)

    rot = frame_count

    rotate_z(radians(90))
    rotate_x(radians(rot / 60.0 * 10))
    rotate_y(radians(rot / 60.0 * 30))

    # Processing blends these additively. Here that looks the same in any order,
    # so this uses alpha blending, where the order of the triangles shows.
    blend_mode(BLEND)

    for i in range(100):
        fill(remap(i % 10, 0, 10, 0, 100), 100, 100, 30)

        begin_shape(TRIANGLES)
        vertex(200, 50, -50)
        vertex(100, 100, 50)
        vertex(100, 0, 20)
        end_shape()

        rotate_y(radians(270.0 / 100))

    if frame_count % 30 == 0:
        print(frame_rate())


run()
