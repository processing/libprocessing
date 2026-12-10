# Mixture
# by Simon Greenwold.
#
# Display a box with three different kinds of lights.
from processing_py import *


def setup():
    size(640, 360)
    mode_3d()
    no_stroke()
    roughness(0.6)


def draw():
    background(0.0)

    # Orange point light on the right
    point_light((150, 100, 0),  # Color
                position=(200, -150, 0))  # Position

    # Blue directional light from the left
    directional_light((0, 102, 255),  # Color
                      look_at=(1, 0, 0))  # The x-, y-, z-axis direction

    # Yellow spotlight from the front
    spot_light((255, 255, 109),  # Color
               angle=PI / 2, softness=0.5,  # Angle, softness
               position=(0, 40, 200),  # Position
               look_at=(0, 40 - 0.5, 200 - 0.5))  # Direction

    rotate_y(remap(mouse_x, 0, width, 0, PI))
    rotate_x(remap(mouse_y, 0, height, 0, PI))
    box(150)


run()
