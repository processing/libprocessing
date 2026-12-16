"""Lights across passes and a light moved between uses: the top three spheres lit from the right; below, the left sphere lit on its right and the right sphere from both sides."""
from processing_py import *

g = None
g_lamp = None
h = None
h_lamp = None
m = None
m_lamp = None


def look(target):
    target.camera_position(0.0, 0.0, 150.0)
    target.camera_look_at(0.0, 0.0, 0.0)


def setup():
    global g, g_lamp, h, h_lamp, m, m_lamp
    size(600, 400)
    g = create_graphics(200, 200)
    g.mode_3d()
    g_lamp = g.create_point_light((1.0, 1.0, 1.0), reach=80.0, range=300.0, radius=0.5)
    g_lamp.position(60.0, 0.0, 60.0)
    h = create_graphics(200, 200)
    h.mode_3d()
    h_lamp = h.create_point_light((1.0, 1.0, 1.0), reach=80.0, range=300.0, radius=0.5)
    h_lamp.position(60.0, 0.0, 60.0)
    m = create_graphics(400, 200)
    m.mode_3d()
    m_lamp = m.create_point_light((1.0, 1.0, 1.0), reach=80.0, range=300.0, radius=0.5)


def draw():
    background(20)

    for x in (0, 200):
        g.begin_draw()
        g.background(20)
        look(g)
        g.no_stroke()
        g.fill(230)
        g.light(g_lamp)
        g.sphere(40.0)
        g.end_draw()
        image(g, x, 0, 200, 200)

    h.begin_draw()
    h.background(20)
    look(h)
    h.no_stroke()
    h.fill(230)
    h.light(h_lamp)
    h.get(0, 0)
    h.sphere(40.0)
    h.end_draw()
    image(h, 400, 0, 200, 200)

    m.begin_draw()
    m.background(20)
    m.camera_position(0.0, 0.0, 300.0)
    m.camera_look_at(0.0, 0.0, 0.0)
    m.no_stroke()
    m.fill(230)
    m_lamp.position(-40.0, 0.0, 30.0)
    m.light(m_lamp)
    m.push_matrix()
    m.translate(-90.0, 0.0, 0.0)
    m.sphere(40.0)
    m.pop_matrix()
    m_lamp.position(140.0, 0.0, 30.0)
    m.light(m_lamp)
    m.push_matrix()
    m.translate(90.0, 0.0, 0.0)
    m.sphere(40.0)
    m.pop_matrix()
    m.end_draw()
    image(m, 0, 200, 400, 200)


run()
