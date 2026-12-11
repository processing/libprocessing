# Get Child.
#
# SVG files can be made of many individual shapes.
# Each of these shapes (called a "child") has its own name
# that can be used to extract it from the "parent" file.
# This example loads a map of the United States and creates
# two new Geometry objects by extracting the data from two states.
from processing_py import *

usa = None
michigan = None
ohio = None


def setup():
    global usa, michigan, ohio
    size(640, 360)
    doc = load_svg("data/usa-wikipedia.svg")
    usa = doc.geometry()
    michigan = doc.geometry("MI")
    ohio = doc.geometry("OH")
    # Disable the colors found in the SVG file
    michigan.clear_colors()
    ohio.clear_colors()


def draw():
    background(1.0)

    # Draw the full map
    fill(255)
    draw_geometry(usa, -600, -180)

    # Set our own coloring
    fill(0.0, 0.2, 0.4)
    no_stroke()
    # Draw a single state
    draw_geometry(michigan, -600, -180)  # Wolverines!

    # Set our own coloring
    fill(0.6, 0.0, 0.0)
    no_stroke()
    # Draw a single state
    draw_geometry(ohio, -600, -180)  # Buckeyes!


run()
