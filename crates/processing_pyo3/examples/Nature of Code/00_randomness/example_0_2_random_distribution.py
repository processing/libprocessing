# Example 0.2: Random Distribution
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

from processing_py import *

# An array to keep track of how often random numbers are picked
random_counts = []
total = 20


def setup():
    size(640, 360)
    for i in range(total):
        random_counts.append(0)


def draw():
    background(1.0)
    index = floor(random(total))
    random_counts[index] += 1

    # Draw a rectangle to graph results
    stroke(0.0)
    stroke_weight(2)
    fill(0.5)
    w = width // len(random_counts)

    for x in range(len(random_counts)):
        rect(x * w, height - random_counts[x], w - 1, random_counts[x])


run()
