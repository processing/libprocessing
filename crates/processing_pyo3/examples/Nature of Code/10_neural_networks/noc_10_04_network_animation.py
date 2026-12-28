# Example 10.4: Network Animation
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

    # Update the Network
    network.update()

    if frame_count % 30 == 0:
        inputs = [random(1), random(1)]
        network.feedforward(inputs)


class Neuron:
    def __init__(self, x, y):
        # Neuron has a position
        self.position = Vec2(x, y)
        # Neuron has a list of connections
        self.connections = []

        # We now track the inputs and sum them
        self.sum = 0

        # The Neuron's size can be animated
        self.r = 32

    # The Neuron fires
    def fire(self):
        self.r = 64  # It suddenly is bigger

        # We send the output through all connections
        for i in range(len(self.connections)):
            c = self.connections[i]
            c.feedforward(self.sum)

    # Receive an input
    def feedforward(self, input):
        # Accumulate it
        self.sum += input
        # Activate it?
        if self.sum > 1:
            self.fire()
            self.sum = 0  # Reset the sum to 0 if it fires

    # Add a Connection
    def add_connection(self, c):
        self.connections.append(c)

    # Draw Neuron as a circle
    def show(self):
        stroke(0.0)
        stroke_weight(1)
        # Brightness is mapped to sum
        b = remap(self.sum, 0, 1, 0, 1.0)

        b += remap(self.r, 32, 64, 0, 500 / 255)

        fill(b)
        ellipse(self.position.x, self.position.y, self.r, self.r)

        # Size shrinks down back to original dimensions
        self.r = lerp(self.r, 32, 0.1)

        # Draw all its connections
        # for i in range(len(self.connections)):
        #     self.connections[i].display()


class Connection:
    def __init__(self, from_, to, w):
        # Connection has a weight
        self.weight = w
        # Connection is from Neuron A to B
        self.a = from_
        self.b = to

        # Variables to track the animation
        self.sending = False
        self.sender = Vec2()

        # Need to store the output for when its time to pass along
        self.output = 0

    # Draw line and traveling circle
    def show(self):
        stroke(0.0)
        stroke_weight(self.weight * 4)
        line(self.a.position.x, self.a.position.y, self.b.position.x, self.b.position.y)

        if self.sending:
            fill(0.0)
            stroke_weight(1)
            ellipse(self.sender.x, self.sender.y, 16, 16)

    # The Connection is active
    def feedforward(self, val):
        self.output = val * self.weight  # Compute output
        self.sender = self.a.position.copy()  # Start animation at Neuron A
        self.sending = True  # Turn on sending

    # Update traveling sender
    def update(self):
        if self.sending:
            # Use a simple interpolation
            self.sender.x = lerp(self.sender.x, self.b.position.x, 0.1)
            self.sender.y = lerp(self.sender.y, self.b.position.y, 0.1)
            d = self.sender.dist(self.b.position)
            # If we've reached the end
            if d < 1:
                # Pass along the output!
                self.b.feedforward(self.output)
                self.sending = False


class Network:
    def __init__(self):
        # The Network has a list of neurons
        self.neurons = []
        # Also storing list of connections ("edges")
        self.connections = []

    # We can add a Neuron
    def add_neuron(self, n):
        self.neurons.append(n)

    # We can connection two Neurons
    def connect(self, a, b):
        c = Connection(a, b, random(1))
        a.add_connection(c)
        self.connections.append(c)

    # Sending an input to the first Neuron
    # We should do something better to track multiple inputs
    def feedforward(self, inputs):
        for i in range(len(inputs)):
            neuron = self.neurons[i]
            neuron.feedforward(inputs[i])

    # Update the animation
    def update(self):
        for i in range(len(self.connections)):
            self.connections[i].update()

    # We can draw the network
    def show(self):
        for i in range(len(self.neurons)):
            self.neurons[i].show()
        for i in range(len(self.connections)):
            self.connections[i].show()


run()
