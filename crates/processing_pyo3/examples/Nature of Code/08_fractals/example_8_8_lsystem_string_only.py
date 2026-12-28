# Example 8.8: L-System String Only
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Simple L-system Sentence Generation
from processing_py import *

# Start with an axiom.
current = "A"
courier = None


def setup():
    global courier
    size(640, 160)
    background(1.0)
    no_loop()
    courier = create_font("courier", 16)
    fill(0.0)
    # 9 generations
    for i in range(9):
        generate()
        # Render text to canvas
        text_font(courier)
        text(str(i) + ": " + current, 4, 20 + i * 16)


def generate():
    global current
    next = ""
    for i in range(len(current)):
        # For every character of the current sentence
        c = current[i]
        # Apply the production rules A->AB, B->A
        if c == "A":
            next += "AB"
        elif c == "B":
            next += "A"
    # Save the next generation
    current = next


run()
