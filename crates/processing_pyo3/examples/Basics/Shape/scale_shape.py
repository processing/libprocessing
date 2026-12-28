# Scale Shape.
# Illustration by George Brower.
#
# Move the mouse left and right to zoom the SVG file.
# This shows how, unlike an imported image, the lines
# remain smooth at any size.
from processing_py import *

bot = None


def setup():
    global bot
    size(640, 360)
    # The file "bot1.svg" must be in the data folder
    # of the current sketch to load successfully
    doc = load_svg("data/bot1.svg")
    bot = doc.geometry()


def draw():
    background(0.4)
    translate(width / 2, height / 2)
    zoom = remap(mouse_x, 0, width, 0.1, 4.5)
    scale(zoom)
    fill(255)
    draw_geometry(bot, -140, -140)


run()
