# Disable Style
# by George Brower.
#
# Shapes are loaded with style information that tells them how
# to draw (e.g. color, stroke weight). The clear_colors()
# method of Geometry removes the colors so that fill() and
# stroke() change the SVGs color. The colors cannot be turned back on,
# so the file is read into two geometries: one keeps its styles.
from processing_py import *

bot = None
plain_bot = None


def setup():
    global bot, plain_bot
    size(640, 360)
    # The file "bot1.svg" must be in the data folder
    # of the current sketch to load successfully
    doc = load_svg("data/bot1.svg")
    bot = doc.geometry()
    plain_bot = doc.geometry()
    plain_bot.clear_colors()  # Ignore the colors in the SVG
    no_loop()


def draw():
    background(0.4)

    # Draw left bot
    fill(0.0, 0.4, 0.6)  # Set the SVG fill to blue
    stroke(255)  # Set the SVG stroke to white
    draw_geometry(plain_bot, 20, 25, 300, 300)

    # Draw right bot
    fill(255)  # Show the SVG's own colors
    draw_geometry(bot, 320, 25, 300, 300)


run()
