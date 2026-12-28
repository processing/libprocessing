# Exercise 5.1
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.

from processing_py import *

# A list for all of our boxes
boxes = []


def setup():
    size(640, 360)


def draw():
    background(0.2)

    # Boxes fall from the top every so often
    if mouse_is_pressed:
        b = Box(mouse_x, mouse_y)
        boxes.append(b)

    # Display all the boxes
    for i in range(len(boxes)):
        boxes[i].display()


# A rectangular box
class Box:
    def __init__(self, x, y):
        self.x = x
        self.y = y
        self.w = 16
        self.h = 16

    # Drawing the box
    def display(self):
        rect_mode(CENTER)
        fill(0.5)
        stroke(0.78)
        stroke_weight(2)
        rect(self.x, self.y, self.w, self.h)


run()
