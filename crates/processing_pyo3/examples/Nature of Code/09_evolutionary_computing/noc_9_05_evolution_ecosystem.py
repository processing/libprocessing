# Example 9.5: Evolution EcoSystem
#
# The Nature of Code
# Daniel Shiffman <http://www.shiffman.net>
# http://natureofcode.com
#
# Copyright (c) 2021 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the p5.js original to processing_py.

# A World of creatures that eat food
# The more they eat, the longer they survive
# The longer they survive, the more likely they are to reproduce
# The bigger they are, the easier it is to land on food
# The bigger they are, the slower they are to find food
# When the creatures die, food is left behind
from processing_py import *

world = None


def setup():
    global world
    size(640, 360)
    # World starts with 20 creatures
    # and 20 pieces of food
    world = World(20)


def draw():
    background(0.69)
    world.run()


# We can add a creature manually if we so desire
def mouse_pressed():
    world.born(mouse_x, mouse_y)


def mouse_dragged():
    world.born(mouse_x, mouse_y)


# Creature class


# Create a "bloop" creature
class Bloop:
    def __init__(self, l, dna_):
        self.position = l.copy()  # Location
        self.health = 200  # Life timer
        self.xoff = random(1000)  # For perlin noise
        self.yoff = random(1000)
        self.dna = dna_  # DNA
        # DNA will determine size and maxspeed
        # The bigger the bloop, the slower it is
        self.maxspeed = remap(self.dna.genes[0], 0, 1, 15, 0)
        self.r = remap(self.dna.genes[0], 0, 1, 0, 50)

    def run(self):
        self.update()
        self.borders()
        self.display()

    # A bloop can find food and eat it
    def eat(self, f):
        food = f.get_food()
        # Are we touching any food objects?
        for i in range(len(food) - 1, -1, -1):
            food_location = food[i]
            d = self.position.dist(food_location)
            # If we are, juice up our strength!
            if d < self.r / 2:
                self.health += 100
                food.pop(i)

    # At any moment there is a teeny, tiny chance a bloop will reproduce
    def reproduce(self):
        # asexual reproduction
        if random(1) < 0.0005:
            # Child is exact copy of single parent
            child_dna = self.dna.copy()
            # Child DNA can mutate
            child_dna.mutate(0.01)
            return Bloop(self.position, child_dna)
        else:
            return None

    # Method to update position
    def update(self):
        # Simple movement based on perlin noise
        vx = remap(noise(self.xoff), 0, 1, -self.maxspeed, self.maxspeed)
        vy = remap(noise(self.yoff), 0, 1, -self.maxspeed, self.maxspeed)
        velocity = Vec2(vx, vy)
        self.xoff += 0.01
        self.yoff += 0.01

        self.position += velocity
        # Death always looming
        self.health -= 0.2

    # Wraparound
    def borders(self):
        if self.position.x < -self.r / 2:
            self.position.x = width + self.r / 2
        if self.position.y < self.r / 2:
            self.position.y = height + self.r / 2
        if self.position.x > width + self.r / 2:
            self.position.x = -self.r / 2
        if self.position.y > height + self.r / 2:
            self.position.y = -self.r / 2

    # Method to display
    def display(self):
        ellipse_mode(CENTER)
        stroke(0.0, self.health / 255)
        fill(0.0, self.health / 255)
        ellipse(self.position.x, self.position.y, self.r, self.r)

    # Death
    def dead(self):
        if self.health < 0.0:
            return True
        else:
            return False


# Class to describe DNA
# Has more features for two parent mating (not used in this example)


# Constructor (makes a random DNA)
class DNA:
    def __init__(self, newgenes=None):
        if newgenes is not None:
            self.genes = newgenes
        else:
            # The genetic sequence
            # DNA is random floating point values between 0 and 1 (!!)
            self.genes = []
            for i in range(1):
                self.genes.append(random(0, 1))

    def copy(self):
        # should switch to fancy JS array copy
        newgenes = []
        for i in range(len(self.genes)):
            newgenes.append(self.genes[i])
        return DNA(newgenes)

    # Based on a mutation probability, picks a new random character in array spots
    def mutate(self, m):
        for i in range(len(self.genes)):
            if random(1) < m:
                self.genes[i] = random(0, 1)


# A collection of food in the world
class Food:
    def __init__(self, num):
        # Start with some food
        self.food = []
        for i in range(num):
            self.food.append(Vec2(random(width), random(height)))

    # Add some food at a location
    def add(self, l):
        self.food.append(l.copy())

    # Display the food
    def run(self):
        for i in range(len(self.food)):
            f = self.food[i]
            rect_mode(CENTER)
            stroke(0.0)
            fill(0.5)
            rect(f.x, f.y, 8, 8)

        # There's a small chance food will appear randomly
        if random(1) < 0.001:
            self.food.append(Vec2(random(width), random(height)))

    # Return the list of food
    def get_food(self):
        return self.food


# The World we live in
# Has bloops and food


# Constructor
class World:
    def __init__(self, num):
        # Start with initial food and creatures
        self.food = Food(num)
        self.bloops = []  # An array for all creatures
        for i in range(num):
            l = Vec2(random(width), random(height))
            dna = DNA()
            self.bloops.append(Bloop(l, dna))

    # Make a new creature
    def born(self, x, y):
        l = Vec2(x, y)
        dna = DNA()
        self.bloops.append(Bloop(l, dna))

    # Run the world
    def run(self):
        # Deal with food
        self.food.run()

        # Cycle through the ArrayList backwards b/c we are deleting
        for i in range(len(self.bloops) - 1, -1, -1):
            # All bloops run and eat
            b = self.bloops[i]
            b.run()
            b.eat(self.food)
            # If it's dead, kill it and make food
            if b.dead():
                self.bloops.pop(i)
                self.food.add(b.position)
            # Perhaps this bloop would like to make a baby?
            child = b.reproduce()
            if child is not None:
                self.bloops.append(child)


run()
