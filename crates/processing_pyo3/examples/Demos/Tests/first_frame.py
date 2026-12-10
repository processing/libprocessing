"""One of everything, captured on the first frame.

A shader or pipeline that is not ready on frame 1 silently drops its draws, so each kind
of draw gets its own part of the canvas: whatever is missing is the kind that dropped.
"""
from processing_py import *
from random import seed, uniform

points = None
instances = None
instance = None
mat = None
checker = None


def setup():
    global points, instances, instance, mat, checker
    size(800, 600)
    mode_3d()

    mat = create_material(load_shader("shaders/custom_material.wesl"), color=[0.3, 0.6, 1.0, 1.0])

    seed(1)
    count = 2000
    points = create_particles(count, attributes=[Attribute.position()])
    positions = []
    for _ in range(count):
        positions.append([220 + uniform(-60, 60), 120 + uniform(-60, 60), uniform(-60, 60)])
    points.buffer("position").write(positions)

    instances = create_particles(7, attributes=[Attribute.position()])
    positions = []
    for i in range(7):
        positions.append([-150 + i * 50, -30, 0])
    instances.buffer("position").write(positions)
    instance = Geometry.sphere(16, 12, 8)

    checker = create_image(8, 8)
    px = []
    for y in range(8):
        for x in range(8):
            if (x + y) % 2 == 0:
                px.append(color(255, 80, 160))
            else:
                px.append(color(255))
    checker.update_pixels(px)


def draw():
    camera_position(0.0, 0.0, 500.0)
    camera_look_at(0.0, 0.0, 0.0)
    background(20)

    # a 2D shape
    no_stroke()
    fill(255, 150, 40)
    rect(-340, -240, 160, 120)

    # strokes
    no_fill()
    stroke(255)
    stroke_weight(6)
    ellipse(0, -180, 140, 110)
    line(-60, -180, 60, -180)

    # text
    no_stroke()
    fill(255)
    text_size(40)
    text_align(CENTER, CENTER)
    text("frame 1", 250, -180)

    # a 3D primitive
    fill(60, 200, 110)
    push_matrix()
    translate(-250, 120, 0)
    rotate_y(0.6)
    rotate_x(0.4)
    box(110)
    pop_matrix()

    # a custom material
    push_style()
    material(mat)
    push_matrix()
    translate(0, 120, 0)
    sphere(65)
    pop_matrix()
    pop_style()

    # particle points
    particles(points)

    # instanced particles
    particles(instances, instance)

    # an image made this frame
    image(checker, 250, -70, 80, 80)


run()
