# Spot.
#
# Move the mouse the change the position and concentation
# of a blue spot light.
from processing_py import *


def setup():
    size(640, 360)
    mode_3d()
    no_stroke()
    fill(0.8)
    roughness(0.6)


def draw():
    background(0.0)

    # Lights are positioned in the original's top-left coordinates
    # Light the bottom of the sphere
    directional_light((51, 102, 126), look_at=(0, -1, 0))

    # Orange light on the upper-right of the sphere
    spot_light((204, 153, 0), angle=PI / 12, softness=1.0,
               position=(360 - width / 2, 160 - height / 2, 600),
               look_at=(360 - width / 2, 160 - height / 2, 0))

    # Moving spotlight that follows the mouse
    spot_light((102, 153, 204), angle=PI / 12, softness=1.0,
               position=(360 - width / 2, mouse_y - height / 2, 600),
               look_at=(360 - width / 2, mouse_y - height / 2, 0))

    sphere(120, 60, 60)


run()
