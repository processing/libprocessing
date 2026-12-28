# Example 7.1: Wolfram Elementary Cellular Automata
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

import math

from processing_py import *

# Array of cells
cells = []
# Starting at generation 0
generation = 0
# Cell size
w = 10

# Rule 90
ruleset = [0, 1, 0, 1, 1, 0, 1, 0]


def setup():
    global cells
    size(640, 320)
    background(1.0)
    # An array of 0s and 1s
    cells = [0] * (width // w)
    for i in range(len(cells)):
        cells[i] = 0
    cells[math.floor(len(cells) / 2)] = 1


def draw():
    global cells, generation
    for i in range(1, len(cells) - 1):
        # Only drawing the cell's with a state of 1
        if cells[i] == 1:
            fill(0.0)
            # Set the y-position according to the generation.
            square(i * w, generation * w, w)

    # Compute the next generation.
    nextgen = cells.copy()
    for i in range(1, len(cells) - 1):
        left = cells[i - 1]
        me = cells[i]
        right = cells[i + 1]
        nextgen[i] = rules(left, me, right)
    cells = nextgen

    # The next generation
    generation += 1

    # Stopping when it gets to the bottom of the canvas
    if generation * w > height:
        no_loop()


# Look up a new state from the ruleset.
def rules(a, b, c):
    s = str(a) + str(b) + str(c)
    index = int(s, 2)
    return ruleset[7 - index]


run()
