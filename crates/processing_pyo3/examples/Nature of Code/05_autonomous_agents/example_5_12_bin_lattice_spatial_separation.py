# Example 5.12: Bin-Lattice Spatial Subdivision
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Demonstration of Craig Reynolds' "Flocking" behavior
# See: http://www.red3d.com/cwr/
# Rules: Cohesion, Separation, Alignment

# Click mouse to add boids into the system
from processing_py import *

flock = None

# bin-lattice spatial subdivision
grid = []
cols = 0
rows = 0
resolution = 40  # adjust as necessary


# Creates 3D Grid Array
def make_3d_array(cols, rows):
    global grid
    grid = []
    while len(grid) <= rows:
        grid.append([])

    for i in range(rows):
        row_list = grid[i]
        while len(row_list) <= cols:
            row_list.append([])


def setup():
    global flock, cols, rows
    size(640, 360)
    cols = floor(width / resolution)
    rows = floor(height / resolution)
    make_3d_array(cols, rows)

    flock = Flock()

    # Add an initial set of boids into the system
    for i in range(800):
        boid = Boid(random(width), random(height))
        flock.add_boid(boid)


def draw():
    background(1.0)

    # Reset grid at the beginning of each frame
    for i in range(rows):
        for j in range(cols):
            grid[i][j].clear()

    # Place each boid into the appropriate cell in the grid
    for boid in flock.boids:
        col = floor(boid.position.x / resolution)
        row = floor(boid.position.y / resolution)
        col = constrain(col, 0, cols - 1)
        row = constrain(row, 0, rows - 1)
        grid[row][col].append(boid)

    # Draw the grid
    stroke(0.78)
    stroke_weight(1)

    # Draw vertical lines
    for i in range(cols + 1):
        x = i * resolution
        line(x, 0, x, height)

    # Draw horizontal lines
    for j in range(rows + 1):
        y = j * resolution
        line(0, y, width, y)

    # Highlight the 3x3 neighborhood the mouse is over
    mouse_col = floor(mouse_x / resolution)
    mouse_row = floor(mouse_y / resolution)
    no_stroke()
    fill(1.0, 0.2, 0.2, 0.39)  # Semi-transparent red
    for i in range(-1, 2):
        for j in range(-1, 2):
            col = mouse_col + i
            row = mouse_row + j
            # Check if the cell is within the grid
            if col >= 0 and col < cols and row >= 0 and row < rows:
                rect(col * resolution, row * resolution, resolution, resolution)

    flock.run()


# Add a new boid into the System
def mouse_dragged():
    flock.add_boid(Boid(mouse_x, mouse_y))


# Boid class
# Methods for Separation, Cohesion, Alignment added
class Boid:
    def __init__(self, x, y):
        self.acceleration = Vec2(0, 0)
        self.velocity = Vec2(random(-1, 1), random(-1, 1))
        self.position = Vec2(x, y)
        self.r = 3.0
        self.maxspeed = 3  # Maximum speed
        self.maxforce = 0.05  # Maximum steering force

    # No argument to run() anymore, could bring in grid
    # but accessing it as global variable instead
    def run(self):
        col = floor(self.position.x / resolution)
        row = floor(self.position.y / resolution)
        neighbors = []

        # Check cells in a 3x3 block around the current boid
        for i in range(-1, 2):
            for j in range(-1, 2):
                new_col = col + i
                new_row = row + j
                # Make sure this is a valid cell
                if new_col >= 0 and new_col < cols and new_row >= 0 and new_row < rows:
                    # Add all boids in this cell to neighbors
                    cell = grid[new_row][new_col]
                    for b in range(len(cell)):
                        neighbors.append(cell[b])

        self.flock(neighbors)
        self.update()
        self.borders()
        self.show()

    def apply_force(self, force):
        # We could add mass here if we want A = F / M
        self.acceleration += force

    # We accumulate a new acceleration each time based on three rules
    def flock(self, boids):
        sep = self.separate(boids)  # Separation
        ali = self.align(boids)  # Alignment
        coh = self.cohesion(boids)  # Cohesion
        # Arbitrarily weight these forces
        sep *= 1.5
        ali *= 1.0
        coh *= 1.0
        # Add the force vectors to acceleration
        self.apply_force(sep)
        self.apply_force(ali)
        self.apply_force(coh)

    # Method to update location
    def update(self):
        # Update velocity
        self.velocity += self.acceleration
        # Limit speed
        self.velocity = self.velocity.limited(self.maxspeed)
        self.position += self.velocity
        # Reset accelertion to 0 each cycle
        self.acceleration *= 0

    # A method that calculates and applies a steering force towards a target
    # STEER = DESIRED MINUS VELOCITY
    def seek(self, target):
        desired = target - self.position  # A vector pointing from the location to the target
        # Normalize desired and scale to maximum speed
        desired = desired.normalized()
        desired *= self.maxspeed
        # Steering = Desired minus Velocity
        steer = desired - self.velocity
        steer = steer.limited(self.maxforce)  # Limit to maximum steering force
        return steer

    def show(self):
        # Draw a triangle rotated in the direction of velocity
        angle = self.velocity.heading()
        fill(0.5)
        stroke(0.0)
        push()
        translate(self.position.x, self.position.y)
        rotate(angle)
        begin_shape()
        vertex(self.r * 2, 0)
        vertex(-self.r * 2, -self.r)
        vertex(-self.r * 2, self.r)
        end_shape(CLOSE)
        pop()

    # Wraparound
    def borders(self):
        if self.position.x < -self.r:
            self.position.x = width + self.r
        if self.position.y < -self.r:
            self.position.y = height + self.r
        if self.position.x > width + self.r:
            self.position.x = -self.r
        if self.position.y > height + self.r:
            self.position.y = -self.r

    # Separation
    # Method checks for nearby boids and steers away
    def separate(self, boids):
        desiredseparation = 25.0
        steer = Vec2(0, 0)
        count = 0
        # For every boid in the system, check if it's too close
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            # If the distance is greater than 0 and less than an arbitrary amount (0 when you are yourself)
            if d > 0 and d < desiredseparation:
                # Calculate vector pointing away from neighbor
                diff = self.position - boids[i].position
                diff = diff.normalized()
                diff /= d  # Weight by distance
                steer += diff
                count += 1  # Keep track of how many
        # Average -- divide by how many
        if count > 0:
            steer /= count

        # As long as the vector is greater than 0
        if steer.mag() > 0:
            # Implement Reynolds: Steering = Desired - Velocity
            steer = steer.normalized()
            steer *= self.maxspeed
            steer -= self.velocity
            steer = steer.limited(self.maxforce)
        return steer

    # Alignment
    # For every nearby boid in the system, calculate the average velocity
    def align(self, boids):
        neighbordist = 50
        sum = Vec2(0, 0)
        count = 0
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            if d > 0 and d < neighbordist:
                sum += boids[i].velocity
                count += 1
        if count > 0:
            sum /= count
            sum = sum.normalized()
            sum *= self.maxspeed
            steer = sum - self.velocity
            steer = steer.limited(self.maxforce)
            return steer
        else:
            return Vec2(0, 0)

    # Cohesion
    # For the average location (i.e. center) of all nearby boids, calculate steering vector towards that location
    def cohesion(self, boids):
        neighbordist = 50
        sum = Vec2(0, 0)  # Start with empty vector to accumulate all locations
        count = 0
        for i in range(len(boids)):
            d = self.position.dist(boids[i].position)
            if d > 0 and d < neighbordist:
                sum += boids[i].position  # Add location
                count += 1
        if count > 0:
            sum /= count
            return self.seek(sum)  # Steer towards the location
        else:
            return Vec2(0, 0)


# Flock object
# Does very little, simply manages the list of all the boids
class Flock:
    def __init__(self):
        # A list for all the boids
        self.boids = []  # Initialize the list

    def run(self):
        for boid in self.boids:
            boid.run()

    def add_boid(self, boid):
        self.boids.append(boid)


run()
