# Shape Vertices.
#
# How to iterate over the vertices of a shape.
# An SVG file is made of many elements, and each
# of them can be loaded as a geometry.
#
# You should iterate through the elements and then
# iterate through their vertices.
from processing_py import *

# The SVG file
uk = None
# One geometry for each of its elements
children = []


def setup():
    global uk
    size(640, 360)
    # Load the file
    uk = load_svg("data/uk.svg")
    for name in uk.names():
        children.append(uk.geometry(name))


def draw():
    background(0.2)
    # Center where we will draw all the vertices
    translate(width / 2 - uk.width / 2, height / 2 - uk.height / 2)

    # Iterate over the children
    for i in range(len(children)):
        child = children[i]
        total = child.vertex_count()

        # Now we can actually get the vertices from each child
        for j in range(total):
            v = child.get_vertex(j)
            # Cycling brightness for each vertex
            stroke(((frame_count + (i + 1) * j) % 255) / 255)
            # Just a dot for each one
            point(v.x, v.y)


run()
