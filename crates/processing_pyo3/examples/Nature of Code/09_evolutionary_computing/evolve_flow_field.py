# Evolve Flow Field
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

# Pathfinding Flowfield w/ Genetic Algorithms

# This example produces an obstacle course with a start and finish
# Virtual "creatures" are rewarded for making it closer to the finish

# Each creature's DNA is a "flowfield" of Vec2s that
# determine steering vectors for each cell on the screen
from processing_py import *

gridscale = 10  # Scale of grid is 1/24 of screen size

diam = 24  # Size of target


class Model:
    def __init__(self):
        # DNA needs one vector for every spot on the grid
        # (it's like a pixel array, but with vectors instead of colors)
        self.dnasize = floor(width / gridscale) * floor(height / gridscale)
        self.lifetime = width / 3  # How long should each generation live

        # Initialize variables
        self.lifecycle = 0  # Timer for cycle of generation
        self.recordtime = self.lifetime  # Fastest time to target
        self.target = Obstacle(width - diam - diam / 2, height / 2 - diam / 2, diam, diam)  # Target position
        self.start = Obstacle(diam / 2, height / 2 - diam / 2, diam, diam)  # Start position

        # Create a population with a mutation rate, and population max
        popmax = 500
        mutation_rate = 0.02
        self.population = Population(mutation_rate, popmax, self.start, self.dnasize)

        # Create the obstacle course
        self.obstacles = []  # an array list to keep track of all the obstacles!
        # self.obstacles.append(Obstacle(width / 4, 80, 10, height - 160))
        # self.obstacles.append(Obstacle(width / 2, 0, 10, height / 2 - 20))
        # self.obstacles.append(Obstacle(width / 2, height - height / 2 + 20, 10, height / 2 - 20))
        # self.obstacles.append(Obstacle(2 * width / 3, height / 2 - height / 8, 10, height / 4))

        self.debug = False

        self.new_obstacle = None


def setup():
    size(640, 360)
    return Model()


def draw(model):
    background(0.82)

    # Draw the target positions
    model.target.display()

    # Draw the obstacles
    for i in range(len(model.obstacles)):
        model.obstacles[i].display()

    # If the generation hasn't ended yet
    if model.lifecycle < model.lifetime:
        model.population.live(model.obstacles, model.target, model.debug)
        if model.population.target_reached(model.target) and model.lifecycle < model.recordtime:
            model.recordtime = model.lifecycle
        model.lifecycle += 1
        # Otherwise a new generation
    else:
        model.lifecycle = 0
        model.population.calc_fitness()
        model.population.natural_selection()
        model.population.generate(model.start)

    # Display some info
    if model.new_obstacle is not None:
        model.new_obstacle.display()

    info = "Generation #: " + str(floor(model.population.get_generations()))
    info += "\nCycles left: " + str(floor(model.lifetime - model.lifecycle))
    info += "\nRecord cycles: " + str(floor(model.recordtime))
    fill(0.0)
    text(info, 10, 20)


def key_pressed(model):
    print(key)
    if key == "d" or key == "D":
        model.debug = not model.debug


def mouse_pressed(model):
    model.new_obstacle = Obstacle(mouse_x, mouse_y, 0, 0)


def mouse_dragged(model):
    model.new_obstacle.w = mouse_x - model.new_obstacle.position.x
    model.new_obstacle.h = mouse_y - model.new_obstacle.position.y


def mouse_released(model):
    model.obstacles.append(model.new_obstacle)
    model.new_obstacle = None


# Pathfinding w/ Genetic Algorithms

# DNA is an array of vectors


# Constructor (makes a DNA of random Vec2s)
class DNA:
    def __init__(self, num):
        # The genetic sequence
        if isinstance(num, list):
            newgenes = num
            self.genes = newgenes
        else:
            self.genes = []
            for i in range(num):
                self.genes.append(Vec2.random())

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
                self.genes[i] = Vec2.random()

    def debug_draw(self):
        cols = floor(width / gridscale)
        rows = floor(height / gridscale)
        for i in range(cols):
            for j in range(rows):
                self.draw_vector(self.genes[i + j * cols], i * gridscale, j * gridscale, gridscale - 2)

    # Renders a vector object 'v' as an arrow and a location 'x,y'
    def draw_vector(self, v, x, y, scayl):
        push()
        arrowsize = 4
        # Translate to location to render vector
        translate(x + gridscale / 2, y)
        stroke(0.0, 0.39)
        # Call vector heading function to get direction (note that pointing up is a heading of 0) and rotate
        rotate(v.heading())
        # Calculate length of vector & scale it to be bigger or smaller if necessary
        len = v.mag() * scayl
        # Draw three lines to make an arrow (draw pointing up since we've rotate to the proper direction)
        line(-len / 2, 0, len / 2, 0)
        # no_fill()
        # ellipse(-len / 2, 0, 2, 2)
        pop()


# Pathfinding w/ Genetic Algorithms

# A class for an obstacle, just a simple rectangle that is drawn
# and can check if a Rocket touches it


# Also using this class for target position
class Obstacle:
    def __init__(self, x, y, w_, h_):
        self.position = Vec2(x, y)
        self.w = w_
        self.h = h_

    def display(self):
        stroke(0.0)
        fill(0.69)
        stroke_weight(2)
        rect_mode(CORNER)
        rect(self.position.x, self.position.y, self.w, self.h)

    def get_center(self):
        return Vec2(self.position.x + self.w / 2, self.position.y + self.h / 2)

    def contains(self, spot):
        if spot.x > self.position.x and spot.x < self.position.x + self.w and spot.y > self.position.y and spot.y < self.position.y + self.h:
            return True
        else:
            return False


# A class to describe a population of "creatures"


# Initialize the population
class Population:
    def __init__(self, m, num, start, dnasize):
        self.mutation_rate = m  # Mutation rate
        self.population = []  # Array to hold the current population
        self.darwin = []  # Array which we will use for our "mating pool"
        self.generations = 0  # Number of generations

        # make a new set of creatures
        for i in range(num):
            self.population.append(Rocket(start.position, DNA(dnasize)))
        self.order = 1  # Keep track of the order of creature's finishing the maze
        # The first one to finish will be #1

    def live(self, obstacles, target, debug):
        record = 100000
        closest = 0
        # For every creature
        for i in range(len(self.population)):
            # If it finishes, mark it down as done!
            if self.population[i].finished(target):
                self.population[i].set_finish(self.order)
                self.order += 1
            # Run it
            self.population[i].run(obstacles, target)

            if self.population[i].record_dist < record:  # and not population[i].dead:
                record = self.population[i].record_dist
                closest = i

        self.population[closest].highlight(target)

        # Drawing one example of the DNA
        if debug:
            self.population[closest].dna.debug_draw()

    # Did anything finish?
    def target_reached(self, target):
        for i in range(len(self.population)):
            if self.population[i].finished(target):
                return True
        return False

    # Calculate fitness for each creature
    def calc_fitness(self):
        for i in range(len(self.population)):
            self.population[i].calc_fitness()
        self.order = 1  # Hmmm, awkward place for this, we have to reset this for the next generation

    # Generate a mating pool
    def natural_selection(self):
        # Clear the ArrayList
        self.darwin = []

        # Calculate total fitness of whole population
        total_fitness = self.get_total_fitness()
        avg_fitness = total_fitness / len(self.population)

        # Calculate normalized fitness for each member of the population
        # Based on normalized fitness, each member will get added to the mating pool a certain number of times a la roulette wheel
        # A higher fitness = more entries to mating pool = more likely to be picked as a parent
        # A lower fitness = fewer entries to mating pool = less likely to be picked as a parent
        count = 0
        for i in range(len(self.population)):
            fitness = self.population[i].get_fitness()
            # if fitness > avg_fitness:
            count += 1
            fitness_normal = fitness / total_fitness
            n = floor(fitness_normal * 50000)  # Arbitrary multiplier, consider mapping fix
            for j in range(n):
                self.darwin.append(self.population[i])
        # print("Total: " + str(count) + " " + str(len(self.population)))

    # Making the next generation
    def generate(self, start):
        # Refill the population with children from the mating pool
        for i in range(len(self.population)):
            m = floor(random(len(self.darwin)))
            d = floor(random(len(self.darwin)))
            # Pick two parents
            mom = self.darwin[m]
            dad = self.darwin[d]
            # Get their genes
            momgenes = mom.get_dna()
            dadgenes = dad.get_dna()
            # Mate their genes
            child = momgenes.crossover(dadgenes)
            # Mutate their genes
            child.mutate(self.mutation_rate)
            # Fill the new population with the new child
            position = start.position.copy()
            self.population[i] = Rocket(position, child)
        self.generations += 1

    def get_generations(self):
        return self.generations

    # compute total fitness for the population
    def get_total_fitness(self):
        total = 0
        for i in range(len(self.population)):
            total += self.population[i].get_fitness()
        return total


# Pathfinding w/ Genetic Algorithms

# Rocket class -- this is just like our Boid / Particle class
# the only difference is that it has DNA & fitness


# constructor
class Rocket:
    def __init__(self, l, dna_):
        # All of our physics stuff
        self.acceleration = Vec2()
        self.velocity = Vec2()
        self.pos = l.copy()
        self.r = 2
        self.dna = dna_
        self.stopped = False  # Am I stuck?
        self.dead = False  # Did I hit an obstacle?
        # What was my finish? (first, second, etc. . . )
        self.finish = 100000  # Some high number to begin with
        self.record_dist = width
        self.fitness = 0

        # Could make this part of DNA??)
        self.maxspeed = 6.0
        self.maxforce = 1.0

    # FITNESS FUNCTION
    # distance = distance from target
    # finish = what order did i finish (first, second, etc. . .)
    # f(distance,finish) =   (1.0f / finish^1.5) * (1.0f / distance^6);
    # a lower finish is rewarded (exponentially) and/or shorter distance to target (exponetially)
    def calc_fitness(self):
        d = self.record_dist
        if d < diam / 2:
            d = 1.0
        # Reward finishing faster and getting closer
        self.fitness = (1 / pow(self.finish, 1.5)) * (1 / pow(d, 6))
        # if dead: fitness = 0

    def set_finish(self, f):
        self.finish = f

    # Run in relation to all the obstacles
    # If I'm stuck, don't bother updating or checking for intersection
    def run(self, obs, target):
        if not self.stopped:
            self.update(target)
            # If I hit an edge or an obstacle
            if self.borders() or self.check_obstacles(obs):
                self.stopped = True
                self.dead = True
        # Draw me!
        self.display()

    # Did I hit an edge?
    def borders(self):
        if self.pos.x < 0 or self.pos.y < 0 or self.pos.x > width or self.pos.y > height:
            return True
        else:
            return False

    # Did I make it to the target?
    def finished(self, target):
        d = self.pos.dist(target.get_center())
        if d < self.record_dist:
            self.record_dist = d

        if target.contains(self.pos):
            self.stopped = True
            return True
        return False

    # Did I hit an obstacle?
    def check_obstacles(self, obs):
        for i in range(len(obs)):
            if obs[i].contains(self.pos):
                return True
        return False

    def update(self, target):
        if not self.finished(target):
            # Where are we?  Our pos will tell us what steering vector to look up in our DNA;
            x = floor(self.pos.x / gridscale)
            y = floor(self.pos.y / gridscale)
            x = int(constrain(x, 0, width / gridscale - 1))  # Make sure we are not off the edge
            y = int(constrain(y, 0, height / gridscale - 1))  # Make sure we are not off the edge

            # Get the steering vector out of our genes in the right spot
            # A little Reynolds steering here
            desired = self.dna.genes[x + y * (width // gridscale)].copy()
            desired *= self.maxspeed
            steer = desired - self.velocity
            self.acceleration += steer
            self.acceleration = self.acceleration.limited(self.maxforce)

            self.velocity += self.acceleration
            self.velocity = self.velocity.limited(self.maxspeed)
            self.pos += self.velocity
            self.acceleration *= 0

    def display(self):
        # fill(0.0, 0.59)
        # stroke(0.0)
        # ellipse(pos.x, pos.y, r, r)
        # theta = self.velocity.heading() + PI / 2
        fill(0.78, 0.39)
        if self.velocity.x == 0:
            fill(1.0, 0.0, 0.0)
        stroke(0.0)
        stroke_weight(0.5)
        ellipse(self.pos.x, self.pos.y, self.r * 2, self.r * 2)
        # push()
        # translate(self.pos.x, self.pos.y)
        # rotate(theta)
        # begin_shape(TRIANGLES)
        # vertex(0, -self.r * 2)
        # vertex(-self.r, self.r * 2)
        # vertex(self.r, self.r * 2)
        # end_shape(CLOSE)
        # pop()

    def highlight(self, target):
        stroke(0.0)
        target_pos = target.get_center()
        line(self.pos.x, self.pos.y, target_pos.x, target_pos.y)
        fill(1.0, 0.0, 0.0, 0.39)
        ellipse(self.pos.x, self.pos.y, 16, 16)

    def get_fitness(self):
        return self.fitness

    def get_dna(self):
        return self.dna

    def is_stopped(self):
        return self.stopped


run()
