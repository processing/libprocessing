# Example 10.1: Perceptron
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.

# Simple Perceptron Example
# See: http://en.wikipedia.org/wiki/Perceptron

# Code based on text "Artificial Intelligence", George Luger
from processing_py import *

# A list of points we will use to "train" the perceptron
training = [None] * 2000
# A Perceptron object
ptron = None

# We will train the perceptron with one "Point" object at a time
count = 0

# Coordinate space
xmin = -1
ymin = -1
xmax = 1
ymax = 1


# The function to describe a line
def f(x):
    y = 0.3 * x + 0.4
    return y


def setup():
    global ptron
    size(400, 400)

    # The perceptron has 3 inputs -- x, y, and bias
    # Second value is "Learning Constant"
    ptron = Perceptron(3, 0.001)  # Learning Constant is low just b/c it's fun to watch, this is not necessarily optimal

    # Create a random set of training points and calculate the "known" answer
    for i in range(len(training)):
        x = random(xmin, xmax)
        y = random(ymin, ymax)
        answer = 1
        if y < f(x):
            answer = -1
        training[i] = {"input": [x, y, 1], "output": answer}


def draw():
    global count
    background(0.0)

    # Draw the line
    stroke_weight(1)
    stroke(1.0)
    x1 = remap(xmin, xmin, xmax, 0, width)
    y1 = remap(f(xmin), ymin, ymax, height, 0)
    x2 = remap(xmax, xmin, xmax, 0, width)
    y2 = remap(f(xmax), ymin, ymax, height, 0)
    line(x1, y1, x2, y2)

    # Draw the line based on the current weights
    # Formula is weights[0]*x + weights[1]*y + weights[2] = 0
    stroke(1.0)
    stroke_weight(2)
    weights = ptron.get_weights()
    x1 = xmin
    y1 = (-weights[2] - weights[0] * x1) / weights[1]
    x2 = xmax
    y2 = (-weights[2] - weights[0] * x2) / weights[1]

    x1 = remap(x1, xmin, xmax, 0, width)
    y1 = remap(y1, ymin, ymax, height, 0)
    x2 = remap(x2, xmin, xmax, 0, width)
    y2 = remap(y2, ymin, ymax, height, 0)
    line(x1, y1, x2, y2)

    # Train the Perceptron with one "training" point at a time
    ptron.train(training[count]["input"], training[count]["output"])
    count = (count + 1) % len(training)

    # Draw all the points based on what the Perceptron would "guess"
    # Does not use the "known" correct answer
    for i in range(count):
        stroke(1.0)
        stroke_weight(1)
        fill(1.0)
        guess = ptron.feedforward(training[i]["input"])
        if guess > 0:
            no_fill()

        x = remap(training[i]["input"][0], xmin, xmax, 0, width)
        y = remap(training[i]["input"][1], ymin, ymax, height, 0)
        ellipse(x, y, 8, 8)


# Perceptron Class


# Perceptron is created with n weights and learning constant
class Perceptron:
    def __init__(self, n, c):
        # Array of weights for inputs
        self.weights = [0] * n
        # Start with random weights
        for i in range(len(self.weights)):
            self.weights[i] = random(-1, 1)
        self.c = c  # learning rate/constant

    # Function to train the Perceptron
    # Weights are adjusted based on "desired" answer
    def train(self, inputs, desired):
        # Guess the result
        guess = self.feedforward(inputs)
        # Compute the factor for changing the weight based on the error
        # Error = desired output - guessed output
        # Note this can only be 0, -2, or 2
        # Multiply by learning constant
        error = desired - guess
        # Adjust weights based on weightChange * input
        for i in range(len(self.weights)):
            self.weights[i] += self.c * error * inputs[i]

    # Guess -1 or 1 based on input values
    def feedforward(self, inputs):
        # Sum all values
        sum = 0
        for i in range(len(self.weights)):
            sum += inputs[i] * self.weights[i]
        # Result is sign of the sum, -1 or 1
        return self.activate(sum)

    def activate(self, sum):
        if sum > 0:
            return 1
        else:
            return -1

    # Return weights
    def get_weights(self):
        return self.weights


run()
