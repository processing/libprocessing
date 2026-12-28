# Example 0.5: Accept-Reject Distribution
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

    # Pick a random number and increase the count
    index = int(acceptreject() * len(random_counts))
    random_counts[index] += 1

    # Draw a rectangle to graph results
    stroke(0.0)
    stroke_weight(2)
    fill(0.5)

    w = width // len(random_counts)

    for x in range(len(random_counts)):
        rect(x * w, height - random_counts[x], w - 1, random_counts[x])


# An algorithm for picking a random number based on monte carlo method
# Here probability is determined by formula y = x
def acceptreject():
    # We do this “forever” until we find a qualifying random value.
    while True:
        # Pick a random value.
        r1 = random(1)
        # Assign a probability.
        probability = r1
        # Pick a second random value.
        r2 = random(1)

        # {!3} Does it qualify?  If so, we’re done!
        if r2 < probability:
            return r1


run()
