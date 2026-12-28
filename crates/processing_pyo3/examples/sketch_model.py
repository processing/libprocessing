"""Bouncing balls kept in a model instead of globals.

setup() returns the model, and update(), draw() and the event callbacks receive it.
Click to add a ball. Press a key to start again.
"""
from processing_py import *


class Ball:
    def __init__(self, x, y, speed_x, speed_y):
        self.x = x
        self.y = y
        self.speed_x = speed_x
        self.speed_y = speed_y
        self.radius = 20


class Model:
    def __init__(self):
        self.balls = []
        for i in range(12):
            self.balls.append(Ball(60 + i * 40, 60 + i * 20, 2 + i * 0.3, 3 - i * 0.2))


def setup():
    size(600, 400)
    return Model()


def update(model):
    for ball in model.balls:
        ball.x += ball.speed_x
        ball.y += ball.speed_y
        if ball.x < ball.radius or ball.x > width - ball.radius:
            ball.speed_x = -ball.speed_x
        if ball.y < ball.radius or ball.y > height - ball.radius:
            ball.speed_y = -ball.speed_y


def draw(model):
    background(24, 26, 32)
    no_stroke()
    fill(240, 170, 90)
    for ball in model.balls:
        circle(ball.x, ball.y, ball.radius * 2)


def mouse_pressed(model):
    model.balls.append(Ball(mouse_x, mouse_y, 3, 2))


def key_pressed(model):
    return Model()


run()
