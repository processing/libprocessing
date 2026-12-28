# Example 11.1: Flappy Bird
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

bird = None
pipes = []


def setup():
    global bird
    size(640, 360)
    bird = Bird()
    pipes.append(Pipe())


def draw():
    background(1.0)

    for i in range(len(pipes) - 1, -1, -1):
        pipes[i].show()
        pipes[i].update()

        if pipes[i].collides(bird):
            text("OOPS!", pipes[i].x, pipes[i].top + 20)

        if pipes[i].offscreen():
            pipes.pop(i)

    bird.update()
    bird.show()

    if frame_count % 100 == 0:
        pipes.append(Pipe())


def mouse_pressed():
    bird.flap()


class Bird:
    def __init__(self):
        # The bird's position (x will be constant)
        self.x = 50
        self.y = 120

        # Velocity and forces are scalar since the bird only moves along the y-axis
        self.velocity = 0
        self.gravity = 0.5
        self.flap_force = -10

    # The bird flaps its wings
    def flap(self):
        self.velocity += self.flap_force

    def update(self):
        # Add gravity
        self.velocity += self.gravity
        self.y = int(self.y + self.velocity)
        # Dampen velocity
        self.velocity *= 0.95

        # Handle the "floor"
        if self.y > height:
            self.y = height
            self.velocity = 0

    def show(self):
        stroke_weight(2)
        stroke(0.0)
        fill(0.5)
        circle(self.x, self.y, 16)


class Pipe:
    def __init__(self):
        self.spacing = 100
        self.top = random(height - self.spacing)
        self.bottom = self.top + self.spacing
        self.x = width
        self.w = 20
        self.velocity = 2

    def collides(self, bird):
        # Is the bird within the vertical range of the top or bottom pipe?
        vertical_collision = bird.y < self.top or bird.y > self.bottom
        # Is the bird within the horizontal range of the pipes?
        horizontal_collision = bird.x > self.x and bird.x < self.x + self.w
        # If it's both a vertical and horizontal hit, it's a hit!
        return vertical_collision and horizontal_collision

    def show(self):
        fill(0.0)
        no_stroke()
        rect(self.x, 0, self.w, self.top)
        rect(self.x, self.bottom, self.w, height - self.bottom)

    def update(self):
        self.x -= self.velocity

    def offscreen(self):
        return self.x < -self.w


run()
