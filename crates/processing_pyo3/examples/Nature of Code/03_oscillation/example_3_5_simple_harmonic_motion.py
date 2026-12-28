# Example 3.5: Simple Harmonic Motion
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


def draw():
    background(1.0)

    period = 120
    amplitude = 200

    # Calculating horizontal position according to formula for simple harmonic motion
    x = amplitude * sin((TWO_PI * frame_count) / period)

    stroke(0.0)
    stroke_weight(2)
    fill(0.5)
    translate(width / 2, height / 2)
    line(0, 0, x, 0)
    circle(x, 0, 48)


run()
