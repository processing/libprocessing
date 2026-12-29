# Distance 1D.
#
# Move the mouse left and right to control the
# speed and direction of the moving shapes.
from processing_py import *

thin = 8
thick = 36

# One value for each of the four shapes
xpos = None
sizes = Vec4(thin, thick, thin, thick)
speeds = Vec4(1 / 16, 1 / 64, -1 / 16, -1 / 64)


def setup():
    global xpos
    size(640, 360)
    no_stroke()
    xpos = Vec4(width / 2, width / 2, width / 2, width / 2)


def draw():
    background(0.0)

    mx = mouse_x * 0.4 - width / 5.0

    fill(0.4)
    rect(xpos[1], 0, thick, height / 2)
    fill(0.8)
    rect(xpos[0], 0, thin, height / 2)
    fill(0.4)
    rect(xpos[3], height / 2, thick, height / 2)
    fill(0.8)
    rect(xpos[2], height / 2, thin, height / 2)

    for i in range(4):
        xpos[i] += mx * speeds[i]
        # Wrap around at the edges
        if xpos[i] < -sizes[i]:
            xpos[i] = width
        elif xpos[i] > width:
            xpos[i] = -sizes[i]


run()
