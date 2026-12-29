# Example 9.3: Smart Rockets
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.

# Smart Rockets w/ Genetic Algorithms

# Each Rocket's DNA is an array of Vec2s
# Each Vec2 acts as a force for each frame of animation
# Imagine an booster on the end of the rocket that can polet in any direction
# and fire at any strength every frame

# The Rocket's fitness is a function of how close it gets to the target as well as how fast it gets there

# This example is inspired by Jer Thorp's Smart Rockets
# http://www.blprnt.com/smartrockets/
from processing_py import *

# diam = 24          # Size of target


class Model:
    def __init__(self):
        # The number of cycles we will allow a generation to live
        self.lifetime = 300

        # Initialize variables
        self.lifecycle = 0  # Timer for cycle of generation
        self.recordtime = self.lifetime  # Fastest time to target

        self.target = Obstacle(width / 2 - 12, 24, 24, 24)  # Target position

        # Create a population with a mutation rate, and population max
        mutation_rate = 0.01
        self.population = Population(mutation_rate, 50, self.lifetime)

        # Create the obstacle course
        self.obstacles = []  # an array list to keep track of all the obstacles!
        self.obstacles.append(Obstacle(width / 2 - 100, height / 2, 200, 10))


def setup():
    size(640, 360)
    return Model()


def draw(model):
    background(0.5)

    # Draw the start and target positions
    model.target.display()

    # If the generation hasn't ended yet
    if model.lifecycle < model.lifetime:
        model.population.live(model.obstacles, model.target)
        if model.population.target_reached() and model.lifecycle < model.recordtime:
            model.recordtime = model.lifecycle
        model.lifecycle += 1
        # Otherwise a new generation
    else:
        model.lifecycle = 0
        model.population.calc_fitness()
        model.population.selection()
        model.population.reproduction()

    # Draw the obstacles
    for i in range(len(model.obstacles)):
        model.obstacles[i].display()

    # Display some info
    fill(0.0)
    no_stroke()
    text("Generation #: " + str(model.population.get_generations()), 10, 18)
    text("Cycles left: " + str(model.lifetime - model.lifecycle), 10, 36)
    text("Record cycles: " + str(model.recordtime), 10, 54)


# Move the target if the mouse is pressed
# System will adapt to new target
def mouse_pressed(model):
    model.target.position.x = mouse_x
    model.target.position.y = mouse_y
    model.recordtime = model.lifetime


# Pathfinding w/ Genetic Algorithms


# DNA is an array of vectors
class DNA:
    def __init__(self, newgenes=None, lifetime=0):
        # The maximum strength of the forces
        self.maxforce = 0.1

        # The genetic sequence
        if newgenes is not None:
            self.genes = newgenes
        else:
            self.genes = []
            # Constructor (makes a DNA of random Vec2s)
            for i in range(lifetime):
                angle = random(TWO_PI)
                self.genes.append(Vec2(cos(angle), sin(angle)))
                self.genes[i] *= random(0, self.maxforce)

        # Let's give each Rocket an extra boost of strength for its first frame
        self.genes[0] = self.genes[0].normalized()

    # CROSSOVER
    # Creates new DNA sequence from two (this & and a partner)
    def crossover(self, partner):
        child = []
        # Pick a midpoint
        crossover = int(random(len(self.genes)))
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
                self.genes[i] = Vec2(cos(angle), sin(angle))
                self.genes[i] *= random(0, self.maxforce)
                #        angle = random(-0.1, 0.1)
                #        self.genes[i] = self.genes[i].rotated(angle)
                #        factor = random(0.9, 1.1)
                #        self.genes[i] *= factor
                if i == 0:
                    self.genes[i] = self.genes[i].normalized()


# Pathfinding w/ Genetic Algorithms

# A class for an obstacle, just a simple rectangle that is drawn
# and can check if a Rocket touches it


# Also using this class for target position
class Obstacle:
    def __init__(self, x, y, w, h):
        self.position = Vec2(x, y)
        self.w = w
        self.h = h

    def display(self):
        stroke(0.0)
        fill(0.69)
        stroke_weight(2)
        rect_mode(CORNER)
        rect(self.position.x, self.position.y, self.w, self.h)

    def contains(self, spot):
        if spot.x > self.position.x and spot.x < self.position.x + self.w and spot.y > self.position.y and spot.y < self.position.y + self.h:
            return True
        else:
            return False


# Pathfinding w/ Genetic Algorithms

# A class to describe a population of "creatures"


# Initialize the population
class Population:
    def __init__(self, m, num, lifetime):
        self.mutation_rate = m  # Mutation rate
        self.population = []  # Array to hold the current population
        self.mating_pool = []  # ArrayList which we will use for our "mating pool"
        self.generations = 0  # Number of generations

        # make a new set of creatures
        for i in range(num):
            position = Vec2(width / 2, height + 20)
            self.population.append(Rocket(position, DNA(lifetime=lifetime), num))

    def live(self, os, target):
        # For every creature
        for i in range(len(self.population)):
            # If it finishes, mark it down as done!
            self.population[i].check_target(target)
            self.population[i].run(os)

    # Did anything finish?
    def target_reached(self):
        for i in range(len(self.population)):
            if self.population[i].hit_target:
                return True
        return False

    # Calculate fitness for each creature
    def calc_fitness(self):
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
            n = int(fitness_normal * 100)  # Arbitrary multiplier
            for j in range(n):
                self.mating_pool.append(self.population[i])

    # Making the next generation
    def reproduction(self):
        # Refill the population with children from the mating pool
        for i in range(len(self.population)):
            # Sping the wheel of fortune to pick two parents
            m = int(random(len(self.mating_pool)))
            d = int(random(len(self.mating_pool)))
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
            position = Vec2(width / 2, height + 20)
            self.population[i] = Rocket(position, child, len(self.population))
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


# Rocket class -- this is just like our Boid / Particle class
# the only difference is that it has DNA & fitness
class Rocket:
    def __init__(self, pos, dna, total_rockets):
        # All of our physics stuff
        self.acceleration = Vec2()
        self.velocity = Vec2()
        self.position = pos.copy()
        self.r = 4
        self.dna = dna
        self.finish_time = 0  # We're going to count how long it takes to reach target
        self.record_dist = 10000  # Some high number that will be beat instantly

        self.fitness = 0
        self.gene_counter = 0
        self.hit_obstacle = False  # Am I stuck on an obstacle?
        self.hit_target = False  # Did I reach the target

    # FITNESS FUNCTION
    # distance = distance from target
    # finish = what order did i finish (first, second, etc. . .)
    # f(distance,finish) =   (1.0f / finish^1.5) * (1.0f / distance^6);
    # a lower finish is rewarded (exponentially) and/or shorter distance to target (exponetially)
    def calc_fitness(self):
        if self.record_dist < 1:
            self.record_dist = 1

        # Reward finishing faster and getting close
        self.fitness = 1 / (self.finish_time * self.record_dist)

        # Make the function exponential
        self.fitness = pow(self.fitness, 4)

        if self.hit_obstacle:
            self.fitness *= 0.1  # lose 90% of fitness hitting an obstacle
        if self.hit_target:
            self.fitness *= 2  # twice the fitness for finishing!

    # Run in relation to all the obstacles
    # If I'm stuck, don't bother updating or checking for intersection
    def run(self, os):
        if not self.hit_obstacle and not self.hit_target:
            self.apply_force(self.dna.genes[self.gene_counter])
            self.gene_counter = (self.gene_counter + 1) % len(self.dna.genes)
            self.update()
            # If I hit an edge or an obstacle
            self.obstacles(os)
        # Draw me!
        if not self.hit_obstacle:
            self.display()

    # Did I make it to the target?
    def check_target(self, target):
        d = dist(self.position.x, self.position.y, target.position.x, target.position.y)
        if d < self.record_dist:
            self.record_dist = d

        if target.contains(self.position) and not self.hit_target:
            self.hit_target = True
        elif not self.hit_target:
            self.finish_time += 1

    # Did I hit an obstacle?
    def obstacles(self, os):
        for i in range(len(os)):
            obs = os[i]
            if obs.contains(self.position):
                self.hit_obstacle = True

    def apply_force(self, f):
        self.acceleration += f

    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.acceleration *= 0

    def display(self):
        # background(1.0, 0.0, 0.0)
        theta = self.velocity.heading() + PI / 2
        fill(0.78, 0.39)
        stroke(0.0)
        stroke_weight(1)
        push()
        translate(self.position.x, self.position.y)
        rotate(theta)

        # Thrusters
        rect_mode(CENTER)
        fill(0.0)
        rect(-self.r / 2, self.r * 2, self.r / 2, self.r)
        rect(self.r / 2, self.r * 2, self.r / 2, self.r)

        # Rocket body
        fill(0.69)
        begin_shape(TRIANGLES)
        vertex(0, -self.r * 2)
        vertex(-self.r, self.r * 2)
        vertex(self.r, self.r * 2)
        end_shape()

        pop()

    def get_fitness(self):
        return self.fitness

    def get_dna(self):
        return self.dna

    def stopped(self):
        return self.hit_obstacle


run()
