# Example 9.1: GA Shakespeare
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.
# The p5.js original shows its text in HTML paragraphs, here it is drawn on the canvas.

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

target = None
popmax = 0
mutation_rate = 0
population = None

best_phrase = ""
all_phrases = ""
stats = ""


def setup():
    global target, popmax, mutation_rate, population
    size(800, 740)
    text_font("Courier")
    text_size(12)
    text_leading(14)

    target = "To be or not to be."
    popmax = 200
    mutation_rate = 0.01

    # Create a population with a target phrase, mutation rate, and population max
    population = Population(target, mutation_rate, popmax)


def draw():
    # Generate mating pool
    population.natural_selection()
    # Create next generation
    population.generate()
    # Calculate fitness
    population.calc_fitness()

    population.evaluate()

    # If we found the target phrase, stop
    if population.is_finished():
        # print(millis() / 1000.0)
        no_loop()

    display_info()


def display_info():
    global best_phrase, all_phrases, stats
    # Display current status of population
    answer = population.get_best()

    best_phrase = "Best phrase:\n" + answer

    stats = "total generations:     " + str(population.get_generations()) + "\n"
    stats += "average fitness:       " + str(population.get_average_fitness()) + "\n"
    stats += "total population:      " + str(popmax) + "\n"
    stats += "mutation rate:         " + str(floor(mutation_rate * 100)) + "%"

    all_phrases = "All phrases:\n" + population.all_phrases()

    background(1.0)
    fill(0.0)
    text(best_phrase, 10, 20)
    text(stats, 10, 60)
    text(all_phrases, 600, 20)


# A class to describe a pseudo-DNA, i.e. genotype
#   Here, a virtual organism's DNA is an array of character.
#   Functionality:
#      -- convert DNA into a string
#      -- calculate DNA's "fitness"
#      -- mate DNA with another set of DNA
#      -- mutate DNA


def new_char():
    c = floor(random(63, 123))
    if c == 63:
        c = 32
    if c == 64:
        c = 46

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


# A class to describe a population of virtual organisms
# In this case, each organism is just an instance of a DNA object
class Population:
    def __init__(self, p, m, num):
        self.population = []  # Array to hold the current population
        self.mating_pool = []  # ArrayList which we will use for our "mating pool"
        self.generations = 0  # Number of generations
        self.finished = False  # Are we finished evolving?
        self.target = p  # Target phrase
        self.mutation_rate = m  # Mutation rate
        self.perfect_score = 1

        self.best = ""

        for i in range(num):
            self.population.append(DNA(len(self.target)))
        self.calc_fitness()

    # Fill our fitness array with a value for every member of the population
    def calc_fitness(self):
        for i in range(len(self.population)):
            self.population[i].calc_fitness(target)

    # Generate a mating pool
    def natural_selection(self):
        # Clear the ArrayList
        self.mating_pool = []

        max_fitness = 0
        for i in range(len(self.population)):
            if self.population[i].fitness > max_fitness:
                max_fitness = self.population[i].fitness

        # Based on fitness, each member will get added to the mating pool a certain number of times
        # a higher fitness = more entries to mating pool = more likely to be picked as a parent
        # a lower fitness = fewer entries to mating pool = less likely to be picked as a parent
        for i in range(len(self.population)):
            fitness = remap(self.population[i].fitness, 0, max_fitness, 0, 1)
            n = floor(fitness * 100)  # Arbitrary multiplier, we can also use monte carlo method
            for j in range(n):  # and pick two random numbers
                self.mating_pool.append(self.population[i])

    # Create a new generation
    def generate(self):
        # Refill the population with children from the mating pool
        for i in range(len(self.population)):
            a = floor(random(len(self.mating_pool)))
            b = floor(random(len(self.mating_pool)))
            partner_a = self.mating_pool[a]
            partner_b = self.mating_pool[b]
            child = partner_a.crossover(partner_b)
            child.mutate(self.mutation_rate)
            self.population[i] = child
        self.generations += 1

    def get_best(self):
        return self.best

    # Compute the current "most fit" member of the population
    def evaluate(self):
        worldrecord = 0.0
        index = 0
        for i in range(len(self.population)):
            if self.population[i].fitness > worldrecord:
                index = i
                worldrecord = self.population[i].fitness

        self.best = self.population[index].get_phrase()
        if worldrecord == self.perfect_score:
            self.finished = True

    def is_finished(self):
        return self.finished

    def get_generations(self):
        return self.generations

    # Compute average fitness for the population
    def get_average_fitness(self):
        total = 0
        for i in range(len(self.population)):
            total += self.population[i].fitness
        return total / len(self.population)

    def all_phrases(self):
        everything = ""

        display_limit = min(len(self.population), 50)

        for i in range(display_limit):
            everything += self.population[i].get_phrase() + "\n"
        return everything


run()
