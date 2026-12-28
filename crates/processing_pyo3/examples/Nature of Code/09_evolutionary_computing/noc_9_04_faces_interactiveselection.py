# Example 9.4: Faces (interactive selection)
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.
# The p5.js original has an HTML button and text below its 800 x 124 canvas, here
# the canvas is taller and they are drawn on it.

# Interactive Selection
# http://www.genarts.com/karl/papers/siggraph91.html
from processing_py import *

population = None
info = ""
button = None


def setup():
    global population, info, button
    size(800, 200)
    popmax = 10
    mutation_rate = 0.05  # A pretty high mutation rate here, our population is rather small we need to enforce variety
    # Create a population with a target phrase, mutation rate, and population max
    population = Population(mutation_rate, popmax)
    # A simple button class
    button = Rectangle(10, 140, 160, 22)

    info = ""


def draw():
    global info
    background(1.0)
    # Display the faces
    population.display()
    population.rollover(mouse_x, mouse_y)
    info = "Generation #:" + str(population.get_generations())

    # Draw the button and the info
    push()
    rect_mode(CORNER)
    text_align(LEFT)
    stroke(0.5)
    fill(0.94)
    rect(button.x, button.y, button.width, button.height)
    fill(0.0)
    text("evolve new generation", button.x + 10, button.y + 15)
    text(info, 10, 187)
    pop()


def mouse_pressed():
    if button.contains(mouse_x, mouse_y):
        next_gen()


# If the button is clicked, evolve next generation
def next_gen():
    population.selection()
    population.reproduction()


# Constructor (makes a random DNA)
class DNA:
    def __init__(self, newgenes=None):
        # DNA is random floating point values between 0 and 1 (!!)
        # The genetic sequence
        len_ = 20  # Arbitrary length
        if newgenes is not None:
            self.genes = newgenes
        else:
            self.genes = []
            for i in range(len_):
                self.genes.append(random(0, 1))

    # Crossover
    # Creates new DNA sequence from two (this &
    def crossover(self, partner):
        child = []
        crossover = floor(random(len(self.genes)))
        for i in range(len(self.genes)):
            if i > crossover:
                child.append(self.genes[i])
            else:
                child.append(partner.genes[i])
        newgenes = DNA(child)
        return newgenes

    # Based on a mutation probability, picks a new random character in array spots
    def mutate(self, m):
        for i in range(len(self.genes)):
            if random(1) < m:
                self.genes[i] = random(0, 1)


# The class for our "face", contains DNA sequence, fitness value, position on screen

# Fitness Function f(t) = t (where t is "time" mouse rolls over face)


# Create a new face
class Face:
    def __init__(self, dna_, x_, y_):
        self.rollover_on = False  # Are we rolling over this face?
        self.dna = dna_  # Face's DNA
        self.x = x_  # Position on screen
        self.y = y_
        self.wh = 70  # Size of square enclosing face
        self.fitness = 1  # How good is this face?
        # Using java.awt.Rectangle (see: http://java.sun.com/j2se/1.4.2/docs/api/java/awt/Rectangle.html)
        self.r = Rectangle(self.x - self.wh / 2, self.y - self.wh / 2, self.wh, self.wh)

    # Display the face
    def display(self):
        # We are using the face's DNA to pick properties for this face
        # such as: head size, color, eye position, etc.
        # Now, since every gene is a floating point between 0 and 1, we map the values
        genes = self.dna.genes
        r = remap(genes[0], 0, 1, 0, 70)
        c = color(genes[1], genes[2], genes[3])
        eye_y = remap(genes[4], 0, 1, 0, 5)
        eye_x = remap(genes[5], 0, 1, 0, 10)
        eye_size = remap(genes[5], 0, 1, 0, 10)
        eyecolor = color(genes[4], genes[5], genes[6])
        mouth_color = color(genes[7], genes[8], genes[9])
        mouth_y = remap(genes[5], 0, 1, 0, 25)
        mouth_x = remap(genes[5], 0, 1, -25, 25)
        mouthw = remap(genes[5], 0, 1, 0, 50)
        mouthh = remap(genes[5], 0, 1, 0, 10)

        # Once we calculate all the above properties, we use those variables to draw rects, ellipses, etc.
        push()
        translate(self.x, self.y)
        no_stroke()

        # Draw the head
        fill(c)
        ellipse_mode(CENTER)
        ellipse(0, 0, r, r)

        # Draw the eyes
        fill(eyecolor)
        rect_mode(CENTER)
        rect(-eye_x, -eye_y, eye_size, eye_size)
        rect(eye_x, -eye_y, eye_size, eye_size)

        # Draw the mouth
        fill(mouth_color)
        rect_mode(CENTER)
        rect(mouth_x, mouth_y, mouthw, mouthh)

        # Draw the bounding box
        stroke(0.25)
        if self.rollover_on:
            fill(0.0, 0.25)
        else:
            no_fill()
        rect_mode(CENTER)
        rect(0, 0, self.wh, self.wh)
        pop()

        # Display fitness value
        text_align(CENTER)
        if self.rollover_on:
            fill(0.0)
        else:
            fill(0.25)
        text("" + str(floor(self.fitness)), self.x, self.y + 55)

    def get_fitness(self):
        return self.fitness

    def get_dna(self):
        return self.dna

    # Increment fitness if mouse is rolling over face
    def rollover(self, mx, my):
        if self.r.contains(mx, my):
            self.rollover_on = True
            self.fitness += 0.25
        else:
            self.rollover_on = False


# A class to describe a population of faces
# this hasn't changed very much from example to example


# Create the population
class Population:
    def __init__(self, m, num):
        self.mutation_rate = m  # Mutation rate
        self.population = []  # array to hold the current population
        self.mating_pool = []
        self.generations = 0  # Number of generations
        for i in range(num):
            self.population.append(Face(DNA(), 50 + i * 75, 60))

    # Display all faces
    def display(self):
        for i in range(len(self.population)):
            self.population[i].display()

    # Are we rolling over any of the faces?
    def rollover(self, mx, my):
        for i in range(len(self.population)):
            self.population[i].rollover(mx, my)

    # Generate a mating pool
    def selection(self):
        # Clear the ArrayList
        self.mating_pool = []

        # Calculate total fitness of whole population
        max_fitness = self.get_max_fitness()

        # Calculate fitness for each member of the population (scaled to value between 0 and 1)
        # Based on fitness, each member will get added to the mating pool a certain number of times
        # A higher fitness = more entries to mating pool = more likely to be picked as a parent
        # A lower fitness = fewer entries to mating pool = less likely to be picked as a parent
        for i in range(len(self.population)):
            fitness_normal = remap(self.population[i].get_fitness(), 0, max_fitness, 0, 1)
            n = floor(fitness_normal * 100)  # Arbitrary multiplier
            for j in range(n):
                self.mating_pool.append(self.population[i])

    # Making the next generation
    def reproduction(self):
        # Refill the population with children from the mating pool
        for i in range(len(self.population)):
            # Sping the wheel of fortune to pick two parents
            m = floor(random(len(self.mating_pool)))
            d = floor(random(len(self.mating_pool)))
            # Pick two parents
            mom = self.mating_pool[m]
            dad = self.mating_pool[d]
            # Get their genes
            momgenes = mom.get_dna()
            dadgenes = dad.get_dna()
            # Mate their genes
            child = momgenes.crossover(dadgenes)
            # Mutate their genes
            child.mutate(self.mutation_rate)
            # Fill the new population with the new child
            self.population[i] = Face(child, 50 + i * 75, 60)
        self.generations += 1

    def get_generations(self):
        return self.generations

    # Find highest fitness for the population
    def get_max_fitness(self):
        record = 0
        for i in range(len(self.population)):
            if self.population[i].get_fitness() > record:
                record = self.population[i].get_fitness()
        return record


# Re-implementing java.awt.Rectangle
# so JS mode works
class Rectangle:
    def __init__(self, x, y, w, h):
        self.x = x
        self.y = y
        self.width = w
        self.height = h

    def contains(self, px, py):
        return px > self.x and px < self.x + self.width and py > self.y and py < self.y + self.height


run()
