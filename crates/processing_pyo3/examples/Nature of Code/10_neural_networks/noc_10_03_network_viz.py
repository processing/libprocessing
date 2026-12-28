# Example 10.3: Network Viz
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.

# A static drawing of a Neural Network
from processing_py import *

network = None


def setup():
    global network
    size(640, 360)
    # Create the Network object
    network = Network()

    # Create a bunch of Neurons

    # Two inputs
    x0 = Neuron(-200, -75)
    x1 = Neuron(-200, 75)

    # Two hidden
    h0 = Neuron(0, -75)
    h1 = Neuron(0, 75)

    # One output
    y = Neuron(200, 0)

    # Connect them
    network.connect(x0, h0)
    network.connect(x0, h1)
    network.connect(x1, h0)
    network.connect(x1, h1)
    network.connect(h0, y)
    network.connect(h1, y)

    # Add them to the Network
    network.add_neuron(x0)
    network.add_neuron(x1)
    network.add_neuron(h0)
    network.add_neuron(h1)
    network.add_neuron(y)


def draw():
    background(0.78)
    translate(width / 2, height / 2)
    # Draw the Network
    network.show()
    no_loop()


class Neuron:
    def __init__(self, x, y):
        # Neuron has a position
        self.position = Vec2(x, y)
        # Neuron has a list of connections
        self.connections = []

    # Add a Connection
    def add_connection(self, c):
        self.connections.append(c)

    # Draw Neuron as a circle
    def show(self):
        stroke(0.0)
        stroke_weight(1)
        fill(0.0)
        ellipse(self.position.x, self.position.y, 16, 16)

        # Draw all its connections
        for i in range(len(self.connections)):
            self.connections[i].display()


class Connection:
    def __init__(self, from_, to, w):
        # Connection has a weight
        self.weight = w
        # Connection is from Neuron A to B
        self.a = from_
        self.b = to

    # Drawn as a line
    def display(self):
        stroke(0.0)
        stroke_weight(self.weight * 4)
        line(self.a.position.x, self.a.position.y, self.b.position.x, self.b.position.y)


class Network:
    def __init__(self):
        # The Network has a list of neurons
        self.neurons = []

    # We can add a Neuron
    def add_neuron(self, n):
        self.neurons.append(n)

    # We can connection two Neurons
    def connect(self, a, b):
        c = Connection(a, b, random(1))
        a.add_connection(c)

    # We can draw the network
    def show(self):
        for i in range(len(self.neurons)):
            self.neurons[i].show()


run()
