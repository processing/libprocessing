# Example 8.9: L-System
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

lsystem = None
turtle = None


def setup():
    global lsystem, turtle
    size(640, 360)

    rules = {}
    rules["F"] = "FF+[+F-F-F]-[-F+F+F]"
    lsystem = LSystem("F", rules)
    turtle = Turtle(6, radians(25))

    for i in range(4):
        lsystem.generate()

    # Some other rules
    # ruleset = {}
    # ruleset["F"] = "F[F]-F+F[--F]+F-F"
    # lsystem = LSystem("F-F-F-F", ruleset)
    # turtle = Turtle(4, PI / 2)

    # ruleset = {}
    # ruleset["F"] = "F--F--F--G"
    # ruleset["G"] = "GG"
    # lsystem = LSystem("F--F--F", ruleset)
    # turtle = Turtle(16, PI / 3)


def draw():
    background(1.0)
    translate(width / 2, height)
    turtle.render(lsystem.sentence)
    no_loop()


# An LSystem has a starting sentence
# An a ruleset
# Each generation recursively replaces characters in the sentence
# Based on the ruleset


# Construct an LSystem with a starting sentence and a ruleset
class LSystem:
    def __init__(self, axiom, rules):
        self.sentence = axiom  # The sentence (a String)
        self.ruleset = rules  # The ruleset (a dictionary of rules)

    # Generate the next generation
    def generate(self):
        # An empty string that we will fill
        nextgen = ""
        # For every character in the sentence
        for i in range(len(self.sentence)):
            # What is the character
            c = self.sentence[i]
            # Replace it with itself unless it matches one of our rules
            if c in self.ruleset:
                nextgen += self.ruleset[c]
            else:
                nextgen += c
        # Replace sentence
        self.sentence = nextgen


class Turtle:
    def __init__(self, length, angle):
        self.length = length
        self.angle = angle

    def render(self, sentence):
        stroke(0.0)
        for i in range(len(sentence)):
            c = sentence[i]
            if c == "F" or c == "G":
                line(0, 0, 0, -self.length)
                translate(0, -self.length)
            elif c == "+":
                rotate(self.angle)
            elif c == "-":
                rotate(-self.angle)
            elif c == "[":
                push()
            elif c == "]":
                pop()


run()
