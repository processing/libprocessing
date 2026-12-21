# Load and Display a Shape.
# Illustration by George Brower.
#
# The load_svg() command is used to read simple SVG (Scalable Vector Graphics)
# files into a sketch. This example loads an SVG file of a monster robot face
# and displays it to the screen.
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
    fill(255)
    draw_geometry(bot, 110, 90, 100, 100)  # Draw at coordinate (110, 90) at size 100 x 100
    draw_geometry(bot, 280, 40)  # Draw at coordinate (280, 40) at the default size


run()
