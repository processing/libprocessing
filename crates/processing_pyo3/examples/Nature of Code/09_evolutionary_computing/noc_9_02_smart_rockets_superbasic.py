# Example 9.2: Smart Rockets (super basic)
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.
# The p5.js original shows its info in an HTML paragraph, here it is drawn on the canvas.

# Smart Rockets w/ Genetic Algorithms

# Each Rocket's DNA is an array of Vec2s
# Each Vec2 acts as a force for each frame of animation
# Imagine a booster on the end of the rocket that can point in any direction
# and fire at any strength every frame

# The Rocket's fitness is a function of how close it gets to the target as well as how fast it gets there

# This example is inspired by Jer Thorp's Smart Rockets
# http://www.blprnt.com/smartrockets/
from processing_py import *

lifetime = 0  # How long should each generation live

population = None  # Population

life_counter = 0  # Timer for cycle of generation

target = None  # Target position

info = ""


def setup():
    global lifetime, life_counter, target, population, info
    size(640, 360)
    # The number of cycles we will allow a generation to live
    lifetime = height

    # Initialize variables
    life_counter = 0

    target = Vec2(width / 2, 24)

    # Create a population with a mutation rate, and population max
    mutation_rate = 0.01
    population = Population(mutation_rate, 50)

    info = ""


def draw():
    global life_counter, info
    background(0.4)

    # Draw the start and target positions
    fill(0.0)
    stroke(0.0)
    ellipse(target.x, target.y, 24, 24)

    # If the generation hasn't ended yet
    if life_counter < lifetime:
        population.live()
        life_counter += 1
        # Otherwise a new generation
    else:
        life_counter = 0
        population.fitness()
        population.selection()
        population.reproduction()

    # Display some info
    fill(0.0)
    info = "Generation #: " + str(population.get_generations()) + "\n" + "Cycles left: " + str(lifetime - life_counter)
    text(info, 10, 20)


# Move the target if the mouse is pressed
# System will adapt to new target
def mouse_pressed():
    target.x = mouse_x
    target.y = mouse_y


# DNA is an array of vectors
class DNA:
    def __init__(self, newgenes=None):
        # The maximum strength of the forces
        self.maxforce = 0.1

        if newgenes is not None:
            self.genes = newgenes
        else:
            # The genetic sequence
            self.genes = []
            for i in range(lifetime):
                angle = random(TWO_PI)
                self.genes.append(Vec2.from_angle(angle))
                self.genes[i] *= random(0, self.maxforce)

    # CROSSOVER
    # Creates new DNA sequence from two (this & and a partner)
    def crossover(self, partner):
        child = []
        # Pick a midpoint
        crossover = floor(random(len(self.genes)))
        # Take "half" from one and "half" from the other
        for i in range(len(self.genes)):
            if i > crossover:
                child.append(self.genes[i])
            else:
                child.append(partner.genes[i])
        newgenes = DNA(child)
        return newgenes

    # Based on a mutation probability, picks a new random Vector
    def mutate(self, m):
        for i in range(len(self.genes)):
            if random(1) < m:
                angle = random(TWO_PI)
                self.genes[i] = Vec2.from_angle(angle)
                self.genes[i] *= random(0, self.maxforce)


# Pathfinding w/ Genetic Algorithms
# A class to describe a population of "creatures"


# Initialize the population
class Population:
    def __init__(self, m, num):
        self.mutation_rate = m  # Mutation rate
        self.population = []  # Array to hold the current population
        self.mating_pool = []  # ArrayList which we will use for our "mating pool"
        self.generations = 0  # Number of generations

        # make a new set of creatures
        for i in range(num):
            location = Vec2(width / 2, height + 20)
            self.population.append(Rocket(location, DNA()))

    def live(self):
        # Run every rocket
        for i in range(len(self.population)):
            self.population[i].run()

    # Calculate fitness for each creature
    def fitness(self):
        for i in range(len(self.population)):
            self.population[i].calc_fitness()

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
            location = Vec2(width / 2, height + 20)
            self.population[i] = Rocket(location, child)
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


# Pathfinding w/ Genetic Algorithms

# Rocket class -- this is just like our Boid / Particle class
# the only difference is that it has DNA & fitness
class Rocket:
    def __init__(self, l, dna_):
        # All of our physics stuff
        self.acceleration = Vec2()
        self.velocity = Vec2()
        self.position = l.copy()
        # Size
        self.r = 4
        # Fitness and DNA
        self.fitness = 0
        self.dna = dna_
        # To count which force we're on in the genes
        self.gene_counter = 0

        self.hit_target = False  # Did I reach the target

    # Fitness function
    # fitness = one divided by distance squared
    def calc_fitness(self):
        d = dist(self.position.x, self.position.y, target.x, target.y)
        self.fitness = pow(1 / d, 2)

    # Run in relation to all the obstacles
    # If I'm stuck, don't bother updating or checking for intersection
    def run(self):
        self.check_target()  # Check to see if we've reached the target
        if not self.hit_target:
            self.apply_force(self.dna.genes[self.gene_counter])
            self.gene_counter = (self.gene_counter + 1) % len(self.dna.genes)
            self.update()
        self.display()

    # Did I make it to the target?
    def check_target(self):
        d = dist(self.position.x, self.position.y, target.x, target.y)
        if d < 12:
            self.hit_target = True

    def apply_force(self, f):
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration *= 0

    def display(self):
        theta = self.velocity.heading() + PI / 2
        r = self.r
        stroke(0.0)
        push()
        translate(self.position.x, self.position.y)
        rotate(theta)

        # Thrusters
        rect_mode(CENTER)
        fill(0.0)
        rect(-r / 2, r * 2, r / 2, r)
        rect(r / 2, r * 2, r / 2, r)

        # Rocket body
        fill(1.0)
        begin_shape(TRIANGLES)
        vertex(0, -r * 2)
        vertex(-r, r * 2)
        vertex(r, r * 2)
        end_shape(CLOSE)

        pop()

    def get_fitness(self):
        return self.fitness

    def get_dna(self):
        return self.dna


run()
