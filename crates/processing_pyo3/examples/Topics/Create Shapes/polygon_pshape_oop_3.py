# PolygonPShapeOOP3
#
# Wrapping a retained geometry inside a custom class
# and demonstrating how we can have a multiple objects each
# using the same geometry.
from processing_py import *

# A list of objects
polygons = []

# Three possible shapes
shapes = []


def setup():
    size(640, 360)

    # Everything drawn inside a "with" block is stored in the geometry
    circle = create_geometry()
    with circle:
        no_stroke()
        fill(1.0, 0.5)
        ellipse(0, 0, 100, 100)
    shapes.append(circle)

    square = create_geometry()
    with square:
        no_stroke()
        fill(1.0, 0.5)
        rect(0, 0, 100, 100)
    shapes.append(square)

    star = create_geometry()
    with star:
        no_stroke()
        fill(0.0, 0.5)
        begin_shape()
        vertex(0, -50)
        vertex(14, -20)
        vertex(47, -15)
        vertex(23, 7)
        vertex(29, 40)
        vertex(0, 25)
        vertex(-29, 40)
        vertex(-23, 7)
        vertex(-47, -15)
        vertex(-14, -20)
        end_shape(CLOSE)
    shapes.append(star)

    for i in range(25):
        selection = int(random(len(shapes)))  # Pick a random index
        p = Polygon(shapes[selection])  # Use corresponding geometry to create Polygon
        polygons.append(p)


def draw():
    background(0.4)
    # A white fill shows each geometry in its own colors
    fill(1.0)

    # Display and move them all
    for poly in polygons:
        poly.display()
        poly.move()


# A class to describe a Polygon (with a geometry)
class Polygon:
    def __init__(self, s):
        # The location where we will draw the shape
        self.x = random(width)
        self.y = random(-500, -100)
        # The geometry
        self.s = s
        # Variable for simple motion
        self.speed = random(2, 6)

    # Simple motion
    def move(self):
        self.y += self.speed
        if self.y > height + 100:
            self.y = -100

    # Draw the object
    def display(self):
        push_matrix()
        translate(self.x, self.y)
        draw_geometry(self.s)
        pop_matrix()


run()
