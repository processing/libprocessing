"""One particle system in four graphics: spheres on top (white, cyan), points below."""
from processing_py import *

p = None
particle = None
cyan = None
panels = []


def draw_spheres(g, mat):
    g.begin_draw()
    g.mode_3d()
    g.camera_position(0.0, 0.0, 14.0)
    g.camera_look_at(0.0, 0.0, 0.0)
    g.background(30, 10, 10)
    g.ambient_light(1.0, 1.0)
    if mat is not None:
        g.material(mat)
    g.particles(p, particle)
    g.end_draw()


def draw_points(g):
    g.begin_draw()
    g.mode_3d()
    g.camera_position(0.0, 0.0, 14.0)
    g.camera_look_at(0.0, 0.0, 0.0)
    g.background(10, 10, 30)
    g.stroke(255)
    g.particles(p)
    g.end_draw()


def setup():
    global p, particle, cyan
    size(600, 600)
    p = create_particles(Geometry.sphere(5.0, 16, 12), attributes=[Attribute.position()])
    particle = Geometry.sphere(0.25, 8, 6)
    cyan = create_material(albedo=(0.2, 0.8, 1.0, 1.0))
    for i in range(4):
        panels.append(create_graphics(300, 300))


def draw():
    draw_spheres(panels[0], None)
    draw_spheres(panels[1], cyan)
    draw_points(panels[2])
    draw_points(panels[3])
    background(0)
    image(panels[0], 0, 0)
    image(panels[1], 300, 0)
    image(panels[2], 0, 300)
    image(panels[3], 300, 300)


run()
