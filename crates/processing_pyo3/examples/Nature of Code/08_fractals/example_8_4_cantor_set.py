# Example 8.4: Cantor Set
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Cantor Set
# Renders a simple fractal, the Cantor Set
from processing_py import *


def setup():
    size(640, 120)
    background(1.0)

    # Call the recursive function
    stroke_weight(2)
    cantor(10, 10, 620)


def draw():
    # No need to loop
    no_loop()


def cantor(x, y, length):
    # Stop at 1 pixel!
    if length > 1:
        line(x, y, x + length, y)
        cantor(x, y + 20, length / 3)
        cantor(x + (2 * length) / 3, y + 20, length / 3)


run()
