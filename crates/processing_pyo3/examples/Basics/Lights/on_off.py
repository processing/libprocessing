# On/Off.
#
# Uses the default lights to show a simple box. The lights() function
# is used to turn on the default lighting. Click the mouse to turn the
# lights off.
from processing_py import *

spin = 0.0


def setup():
    size(640, 360)
    mode_3d()
    no_stroke()


def draw():
    global spin
    lights()
    background(0.2)

    # A lit material turns the lights on; unlit() turns them off
    if not mouse_is_pressed:
        roughness(0.6)
    else:
        unlit()

    spin += 0.01

    push_matrix()
    rotate_x(PI / 9)
    rotate_y(PI / 5 + spin)
    box(150)
    pop_matrix()


run()
