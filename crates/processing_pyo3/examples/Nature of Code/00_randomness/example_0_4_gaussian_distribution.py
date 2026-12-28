# Example 0.4: Gaussian Distribution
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


def setup():
    size(640, 360)
    background(1.0)


def draw():
    # A normal distribution with mean 320 and standard deviation 60
    x = random_gaussian() * 60 + 320
    no_stroke()
    fill(0.0, 0.04)
    circle(x, 120, 16)


run()
