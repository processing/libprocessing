# Example 9.1: GA Shakespeare (simplified)
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.
# The p5.js original shows its text in an HTML paragraph, here it is drawn on the canvas.

# Genetic Algorithm, Evolving Shakespeare

# Demonstration of using a genetic algorithm to perform a search

# setup()
#  # Step 1: The Population
#    # Create an empty population (an array or ArrayList)
#    # Fill it with DNA encoded objects (pick random values to start)

# draw()
#  # Step 1: Selection
#    # Create an empty mating pool (an empty ArrayList)
#    # For every member of the population, evaluate its fitness based on some criteria / function,
#      and add it to the mating pool in a manner consistant with its fitness, i.e. the more fit it
#      is the more times it appears in the mating pool, in order to be more likely picked for reproduction.

#  # Step 2: Reproduction Create a new empty population
#    # Fill the new population by executing the following steps:
#       1. Pick two "parent" objects from the mating pool.
#       2. Crossover -- create a "child" object by mating these two parents.
#       3. Mutation -- mutate the child's DNA based on a given probability.
#       4. Add the child object to the new population.
#    # Replace the old population with the new population
#
#   # Rinse and repeat
from processing_py import *

mutation_rate = 0.01  # Mutation rate
total_population = 150  # Total Population

population = None  # Array to hold the current population
mating_pool = None  # ArrayList which we will use for our "mating pool"
target = None  # Target phrase

display = ""


def setup():
    global target, population, display
    size(800, 640)
    text_size(14)
    text_leading(16)
    display = "STARTING"

    target = "to be or not to be"

    population = []

    for i in range(total_population):
        population.append(DNA(len(target)))


def draw():
    global display
    for i in range(len(population)):
        population[i].calc_fitness(target)

    mating_pool = []  # ArrayList which we will use for our "mating pool"

    for i in range(len(population)):
        nnnn = floor(population[i].fitness * 100)  # Arbitrary multiplier, we can also use monte carlo method
        for j in range(nnnn):  # and pick two random numbers
            mating_pool.append(population[i])

    for i in range(len(population)):
        a = floor(random(len(mating_pool)))
        b = floor(random(len(mating_pool)))
        partner_a = mating_pool[a]
        partner_b = mating_pool[b]
        child = partner_a.crossover(partner_b)
        child.mutate(mutation_rate)
        population[i] = child

    everything = ""
    for i in range(len(population)):
        if i % 4 == 0:
            everything += "\n"
        everything += population[i].get_phrase() + "    "

    text_font("Courier")
    display = everything
    background(1.0)
    fill(0.0)
    text(display, 10, 10)
    # no_loop()


# A class to describe a psuedo-DNA, i.e. genotype
#   Here, a virtual organism's DNA is an array of character.
#   Functionality:
#      -- convert DNA into a string
#      -- calculate DNA's "fitness"
#      -- mate DNA with another set of DNA
#      -- mutate DNA


def new_char():
    c = floor(random(64, 123))
    if c == 64:
        c = 32

    return chr(c)


# Constructor (makes a random DNA)
class DNA:
    def __init__(self, num):
        # The genetic sequence
        self.genes = []
        self.fitness = 0
        for i in range(num):
            self.genes.append(new_char())  # Pick from range of chars

    # Converts character array to a String
    def get_phrase(self):
        return "".join(self.genes)

    # Fitness function (returns floating point % of "correct" characters)
    def calc_fitness(self, target):
        score = 0
        for i in range(len(self.genes)):
            if self.genes[i] == target[i]:
                score += 1
        self.fitness = score / len(target)

    # Crossover
    def crossover(self, partner):
        # A new child
        child = DNA(len(self.genes))

        midpoint = floor(random(len(self.genes)))  # Pick a midpoint

        # Half from one, half from the other
        for i in range(len(self.genes)):
            if i > midpoint:
                child.genes[i] = self.genes[i]
            else:
                child.genes[i] = partner.genes[i]
        return child

    # Based on a mutation probability, picks a new random character
    def mutate(self, mutation_rate):
        for i in range(len(self.genes)):
            if random(1) < mutation_rate:
                self.genes[i] = new_char()


run()
