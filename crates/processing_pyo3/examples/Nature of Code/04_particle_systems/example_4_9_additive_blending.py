# Example 4.9: Additive Blending
#
# The Nature of Code
# Daniel Shiffman
# http://natureofcode.com
#
# Copyright (c) 2025 The Nature of Code
# Licensed under the MIT License, see LICENSE.md in the "Nature of Code" folder.
#
# Ported from the Processing original to processing_py.

# Smoke Particle System
#
# A basic smoke effect using a particle system
# Each particle is rendered as an alpha masked image
from processing_py import *

emitter = None
img = None


def setup():
    global emitter, img
    size(640, 360)
    img = load_image("data/texture.png")
    emitter = Emitter(width / 2, height - 75, img)


def draw():
    # Access WEBGL Directly for more blending options?
    # let gl = this._renderer.GL;
    # gl.enable(gl.BLEND);
    # gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);

    background(0.0)
    # Additive blending!
    blend_mode(ADD)

    # Calculate a "wind" force based on mouse horizontal position
    dx = remap(mouse_x, 0, width, -0.2, 0.2)
    wind = Vec2(dx, 0)
    emitter.apply_force(wind)
    emitter.run()
    for i in range(3):
        emitter.add_particle()

    # Draw an arrow representing the wind force
    draw_vector(wind, Vec2(width / 2, 50), 500)


# Renders a vector object 'v' as an arrow and a position 'loc'
def draw_vector(v, pos, scayl):
    push()
    arrowsize = 4
    # Translate to position to render vector
    translate(pos.x, pos.y)
    stroke(1.0)
    # Call vector heading function to get direction (note that pointing up is a heading of 0) and rotate
    rotate(v.heading())
    # Calculate length of vector & scale it to be bigger or smaller if necessary
    len = v.mag() * scayl
    # Draw three lines to make an arrow (draw pointing up since we've rotate to the proper direction)
    line(0, 0, len, 0)
    line(len, 0, len - arrowsize, +arrowsize / 2)
    line(len, 0, len - arrowsize, -arrowsize / 2)
    pop()


# Smoke Particle System


# A class to describe a group of Particles
# A list is used to manage the list of Particles
class Emitter:
    def __init__(self, x, y, img):
        self.origin = Vec2(x, y)  # Initialize the list
        self.particles = []  # Store the origin point
        self.img = img

    def run(self):
        for i in range(len(self.particles) - 1, -1, -1):
            particle = self.particles[i]
            particle.run()
            if particle.is_dead():
                self.particles.pop(i)

    # Method to add a force vector to all particles currently in the system
    def apply_force(self, force):
        # Enhanced loop!!!
        for particle in self.particles:
            particle.apply_force(force)

    def add_particle(self):
        self.particles.append(Particle(self.origin.x, self.origin.y, self.img))


class Particle:
    def __init__(self, x, y, img):
        self.position = Vec2(x, y)
        vx = random_gaussian() * 0.3
        vy = random_gaussian() * 0.3 - 1
        self.velocity = Vec2(vx, vy)
        self.acceleration = Vec2(0, 0)
        self.lifespan = 100.0
        self.img = img

    def run(self):
        self.update()
        self.show()

    # Method to apply a force vector to the Particle object
    # Note we are ignoring "mass" here
    def apply_force(self, f):
        self.acceleration += f

    # Method to update position
    def update(self):
        self.velocity += self.acceleration
        self.position += self.velocity
        self.lifespan -= 2.5
        self.acceleration *= 0  # clear Acceleration

    # Method to display
    def show(self):
        tint(1.0, 100 / 255, 1.0, self.lifespan / 255)
        image_mode(CENTER)
        image(self.img, self.position.x, self.position.y)

    # Is the particle still useful?
    def is_dead(self):
        return self.lifespan < 0.0


run()
