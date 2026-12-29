# ParticleSystemPShape
#
# A particle system optimized for drawing: every particle is drawn
# with one call, from positions, sizes and colors kept on the GPU
from processing_py import *

# Particle System object
ps = None
# An image for the particle's texture
sprite = None


def setup():
    global ps, sprite
    size(640, 360)
    # Load the image
    sprite = load_image("data/sprite.png")
    # A new particle system with 10,000 particles
    ps = ParticleSystem(10000)


def draw():
    background(0.0)
    # Update and display system
    ps.update()
    ps.display()

    # Set the particle system's emitter location to the mouse
    ps.set_emitter(mouse_x, mouse_y)

    # Display frame rate
    fill(1.0)
    text_size(16)
    text("Frame rate: " + str(int(frame_rate())), 10, 20)


# The Particle System
class ParticleSystem:
    def __init__(self, n):
        # It's just a list of particle objects
        self.particles = []
        for i in range(n):
            self.particles.append(Particle())

        # The buffers that all the particles are drawn from
        self.buffers = create_particles(n)
        self.positions = self.buffers.buffer(POSITION)
        self.colors = self.buffers.buffer(COLOR)
        sizes = self.buffers.buffer(SCALE)
        sizes.write([[p.part_size, p.part_size, 1.0] for p in self.particles])

        # Every particle is a textured quad, one unit wide
        self.quad = create_geometry(topology=QUADS)
        self.quad.uv(0, 0)
        self.quad.vertex(-0.5, -0.5, 0)
        self.quad.uv(1, 0)
        self.quad.vertex(0.5, -0.5, 0)
        self.quad.uv(1, 1)
        self.quad.vertex(0.5, 0.5, 0)
        self.quad.uv(0, 1)
        self.quad.vertex(-0.5, 0.5, 0)

    def update(self):
        for p in self.particles:
            p.update()

    def set_emitter(self, x, y):
        for p in self.particles:
            # Each particle gets reborn at the emitter location
            if p.is_dead():
                p.rebirth(x, y)

    def display(self):
        self.positions.write([[p.center.x, p.center.y, 0.0] for p in self.particles])
        self.colors.write([[1.0, 1.0, 1.0, max(p.lifespan, 0) / 255] for p in self.particles])

        push_style()
        no_stroke()
        # Each particle's color fades its sprite
        fill(self.colors)
        texture(sprite)
        particles(self.buffers, self.quad)
        pop_style()


# An individual Particle
class Particle:
    def __init__(self):
        # The particle size
        self.part_size = random(10, 60)
        # A single force
        self.gravity = Vec2(0, 0.1)

        # Set the particle starting location
        self.rebirth(width / 2, height / 2)

    def rebirth(self, x, y):
        a = random(TWO_PI)
        speed = random(0.5, 4)
        # A velocity with random angle and magnitude
        self.velocity = Vec2.from_angle(a)
        self.velocity *= speed
        # Lifespan is tied to alpha
        self.lifespan = 255
        self.center = Vec2(x, y)

    # Is it off the screen, or its lifespan is over?
    def is_dead(self):
        if self.center.x > width or self.center.x < 0 or self.center.y > height or self.center.y < 0 or self.lifespan < 0:
            return True
        else:
            return False

    def update(self):
        # Decrease life
        self.lifespan = self.lifespan - 1
        # Apply gravity
        self.velocity += self.gravity
        # Move the particle according to its velocity
        self.center += self.velocity


run()
