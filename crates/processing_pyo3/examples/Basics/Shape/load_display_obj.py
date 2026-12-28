# Load and Display an OBJ Shape.
#
# The load_model() command is used to read OBJ (Object) files into a
# sketch. This example loads an OBJ file of a rocket and displays it
# to the screen.
from processing_py import *

rocket = None
skin = None
ry = 0.0


def setup():
    global rocket, skin
    size(640, 360)
    mode_3d()
    rocket = load_model("data/rocket.obj")
    skin = load_image("data/rocket.png")
    roughness(0.6)


def draw():
    global ry
    lights()
    background(0.0)

    translate(0, 100, -200)
    rotate_z(PI)
    rotate_y(ry)
    no_stroke()
    texture(skin)
    draw_geometry(rocket)

    ry += 0.02


run()
